# Dùng Resa trong terminal

[Cài đặt trên Linux](build.md#linux-installation) · [English](terminal.md) · [Cách viết quy tắc](external/how-to-rules.vi-VN.md)

Gõ `resa` rồi nhấn **Space** để bật bảo vệ. Khi tàu chạy, Resa đã bắt đầu lọc. Lần đầu sử dụng, hệ thống có thể hỏi bạn có muốn cài chứng chỉ để lọc HTTPS hay không.

![Tìm quy tắc chặn player.js rồi cho phép trình phát hoạt động trên trang bài học](terminal.gif)

Tôi vừa chặn luôn trình phát của mình. Được cái, tìm ra thủ phạm cũng nhanh.

Nhấn **B** để xem các yêu cầu bị chặn. Dùng phím mũi tên chọn `player.js` rồi nhấn **Enter**. Cuối màn hình có tên bộ lọc và quy tắc đã chặn tệp. Nhấn **Tab** hoặc **Shift+Tab** để chuyển qua lại giữa nhật ký và quy tắc cá nhân.

## Sửa resa.conf

Nhấn **E** hoặc gõ `resa config edit`. Resa mở trình soạn thảo bạn chọn trong `$VISUAL` hoặc `$EDITOR`. Nếu bạn chưa đặt biến nào, Resa mở `vi`.

Gõ `resa config init` để tạo [tệp mẫu](../core/resa.conf). Lệnh này giữ nguyên tệp có sẵn. Gõ `resa config` để xem đường dẫn, mặc định là `~/.config/resa/resa.conf`.

Chứng chỉ gốc và ảnh riêng không chỉnh được trong tệp này. Để gỡ chứng chỉ, chạy `resa-core --uninstall-ca`. Ảnh riêng thì chọn trong ứng dụng.

```toml
dns = "system"
lists = []
rules = [
  "||localhost/ad.js$script",
  "||localhost/player.js$script",
  "@@||localhost/player.js$script,domain=lesson.example",
]
```

Trong video, tôi dùng `lists = []` để thử riêng ba quy tắc này. Bỏ dòng đó nếu bạn muốn giữ các bộ lọc đang dùng. Lưu tệp rồi tải lại trang. Trên `lesson.example`, trình phát hoạt động còn `ad.js` vẫn nhận mã 403.

Mỗi mục trong tệp được ưu tiên hơn mục tương ứng trên ứng dụng. **Nếu bạn nhập một danh sách, Resa thay toàn bộ danh sách cũ.** Gõ `resa rules` và `resa lists` để xem trước. Xóa mục khỏi tệp để dùng lại thiết lập trên ứng dụng.

Resa tự đọc lại khi bạn lưu. Nhấn **R** để đọc ngay, hoặc gõ `resa config check` để kiểm tra cú pháp TOML, tên mục và kiểu dữ liệu. Nếu bạn nhập sai, Resa đang chạy vẫn giữ thiết lập hợp lệ gần nhất. Sau khi đổi `port`, `pac_port` hoặc `ignored_hosts`, hãy tắt rồi bật lại bảo vệ.

Gõ `resa --help` để xem tất cả các lệnh, hoặc `resa-core --help` để xem các tùy chọn của tiến trình chạy nền.

Đặt `motion = false` để tắt hoạt ảnh. Nhấn **Q** để đóng giao diện terminal. Resa vẫn lọc cho đến khi bạn gõ `resa off`. Nếu chỉ dùng terminal, gõ `resa quit` để thoát hẳn.
