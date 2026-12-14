package main

import (
	"bufio"
	"context"
	"encoding/json"
	"errors"
	"net"
	"sync"
	"time"

	"github.com/irbis-sh/zen-desktop/internal/app"
)

type server struct {
	app     *app.App
	cancel  context.CancelFunc
	mu      sync.Mutex
	clients map[*client]struct{}
}

type client struct {
	net.Conn
	writeMu                  sync.Mutex
	status, config, activity chan struct{}
}

type request struct {
	Version string          `json:"jsonrpc"`
	Method  string          `json:"method"`
	ID      json.RawMessage `json:"id"`
	Params  json.RawMessage `json:"params"`
}

// Never let a slow reader block the proxy. Each invalidation represents
// all changes since the previous one; the client pulls the latest snapshot.
func (s *server) notify(topic string) {
	s.mu.Lock()
	defer s.mu.Unlock()
	for c := range s.clients {
		ch := c.status
		switch topic {
		case "activity":
			ch = c.activity
		case "config":
			ch = c.config
		}
		select {
		case ch <- struct{}{}:
		default:
		}
	}
}

func (s *server) serve(conn net.Conn) {
	c := &client{
		Conn:     conn,
		status:   make(chan struct{}, 1),
		config:   make(chan struct{}, 1),
		activity: make(chan struct{}, 1),
	}
	s.mu.Lock()
	s.clients[c] = struct{}{}
	s.mu.Unlock()
	done := make(chan struct{})
	defer func() {
		s.mu.Lock()
		delete(s.clients, c)
		s.mu.Unlock()
		close(done)
		conn.Close()
	}()
	go func() {
		for {
			var topic string
			select {
			case <-done:
				return
			case <-c.status:
				topic = "status"
			case <-c.config:
				topic = "config"
			case <-c.activity:
				topic = "activity"
			}
			c.send(map[string]any{"jsonrpc": "2.0", "method": "changed", "params": map[string]string{"topic": topic}})
		}
	}()
	scanner := bufio.NewScanner(conn)
	scanner.Buffer(nil, 16<<20)
	for scanner.Scan() {
		var req request
		if !json.Valid(scanner.Bytes()) {
			c.fail(nil, -32700, "Parse error")
			continue
		}
		if json.Unmarshal(scanner.Bytes(), &req) != nil || req.Version != "2.0" || req.Method == "" || (len(req.ID) > 0 && !validID(req.ID)) {
			c.fail(nil, -32600, "Invalid Request")
			continue
		}
		if len(req.Params) > 0 && req.Params[0] != '{' {
			s.reply(c, req, nil, app.ErrParams)
			continue
		}
		if req.Method == "StartProxy" {
			result := s.app.StartProxy()
			go func() { s.reply(c, req, nil, <-result) }()
			continue
		}
		result, err := s.app.Call(req.Method, req.Params)
		s.reply(c, req, result, err)
	}
}

func validID(id json.RawMessage) bool {
	return id[0] == '"' || id[0] == '-' || id[0] >= '0' && id[0] <= '9' || string(id) == "null"
}

func (s *server) reply(c *client, r request, result any, err error) {
	if r.ID != nil {
		if err != nil {
			code := -32000
			switch {
			case errors.Is(err, app.ErrMethod):
				code = -32601
			case errors.Is(err, app.ErrParams):
				code = -32602
			}
			c.fail(r.ID, code, err.Error())
		} else {
			c.send(map[string]any{"jsonrpc": "2.0", "id": r.ID, "result": result})
		}
	}
	if r.Method == "Quit" && !errors.Is(err, app.ErrParams) {
		s.cancel()
	}
}

func (c *client) fail(id json.RawMessage, code int, msg string) {
	c.send(map[string]any{"jsonrpc": "2.0", "id": id, "error": map[string]any{"code": code, "message": msg}})
}

func (c *client) send(message any) {
	c.writeMu.Lock()
	defer c.writeMu.Unlock()
	c.SetWriteDeadline(time.Now().Add(5 * time.Second))
	if err := json.NewEncoder(c).Encode(message); err != nil {
		c.Close()
	}
}
