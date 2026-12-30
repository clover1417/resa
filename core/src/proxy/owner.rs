//! Finds the process on the other end of a loopback connection.

use serde_json::{Value as V, json};
use std::{fs, net::SocketAddr, os::unix::fs::MetadataExt, sync::Mutex};

pub async fn of(client: SocketAddr, proxy: u16) -> V {
    let found =
        tokio::task::spawn_blocking(move || describe(find_pid(client.port(), proxy)?)).await;
    found
        .ok()
        .flatten()
        .unwrap_or_else(|| json!({"id":0,"name":"","diskPath":""}))
}

fn describe(pid: u32) -> Option<V> {
    let path = fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    Some(json!({"id":pid,"name":path.file_name()?.to_string_lossy(),"diskPath":path}))
}

/// The owning uid and the inode of the socket bound to `port`, from `/proc/net/tcp`.
fn socket_in(table: &str, port: u16, proxy: u16) -> Option<(u32, &str)> {
    let local = format!("0100007F:{port:04X}");
    let remote = format!("0100007F:{proxy:04X}");
    table.lines().find_map(|line| {
        let mut columns = line.split_whitespace();
        if columns.nth(1)? != local || columns.next()? != remote || columns.next()? != "01" {
            return None;
        }
        let uid = columns.nth(3)?.parse().ok()?;
        let inode = columns.nth(1)?;
        (inode != "0").then_some((uid, inode))
    })
}

fn holds(pid: u32, socket: &str) -> bool {
    fs::read_dir(format!("/proc/{pid}/fd")).is_ok_and(|files| {
        files
            .flatten()
            .any(|f| fs::read_link(f.path()).is_ok_and(|v| v.as_os_str() == socket))
    })
}

fn scan(uid: u32, socket: &str, skip: &[u32]) -> Option<u32> {
    fs::read_dir("/proc").ok()?.flatten().find_map(|p| {
        let pid = p.file_name().to_str()?.parse::<u32>().ok()?;
        let searchable = !skip.contains(&pid) && p.metadata().ok()?.uid() == uid;
        (searchable && holds(pid, socket)).then_some(pid)
    })
}

fn find_pid(port: u16, proxy: u16) -> Option<u32> {
    // Walking every descriptor of every process costs tens of milliseconds, and the
    // same few processes open nearly all connections.
    static RECENT: Mutex<Vec<u32>> = Mutex::new(Vec::new());
    let table = fs::read_to_string("/proc/net/tcp").ok()?;
    let (uid, inode) = socket_in(&table, port, proxy)?;
    let socket = format!("socket:[{inode}]");
    let known = RECENT.lock().unwrap().clone();
    let pid = known
        .iter()
        .copied()
        .find(|&pid| holds(pid, &socket))
        .or_else(|| scan(uid, &socket, &known))?;
    let mut recent = RECENT.lock().unwrap();
    recent.retain(|&p| p != pid);
    recent.insert(0, pid);
    recent.truncate(16);
    Some(pid)
}

#[cfg(test)]
mod tests {
    #[test]
    fn reused_port_does_not_identify_a_stale_or_unrelated_browser() {
        let table = "0: 0100007F:C350 0100007F:2000 06 0:0 00:0 0 1001 0 0
1: 0100007F:C350 0100007F:1F91 01 0:0 00:0 0 1001 0 333
2: 0100007F:C350 0100007F:1F90 01 0:0 00:0 0 1001 0 222";
        assert_eq!(super::socket_in(table, 50000, 8080), Some((1001, "222")));
    }

    #[test]
    fn reads_the_client_end_of_the_table() {
        let table = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 0100007F:1F90 0100007F:C350 01 00000000:00000000 00:00000000 00000000  1000        0 111 1
   1: 0100007F:C350 0100007F:1F90 01 00000000:00000000 00:00000000 00000000  1001        0 222 1";
        assert_eq!(super::socket_in(table, 50000, 8080), Some((1001, "222")));
        assert_eq!(super::socket_in(table, 12345, 8080), None);
    }
}
