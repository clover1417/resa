# Dùng Resa trong terminal

[Cài đặt](../README.md#install) · [English](terminal.md) · [Cách viết quy tắc](external/how-to-rules.vi-VN.md)

Gõ `resa` rồi nhấn **Space** để bật bảo vệ. Khi tàu chạy, Resa đã bắt đầu lọc. Lần đầu sử dụng, hệ thống có thể hỏi bạn có muốn cài chứng chỉ để lọc HTTPS hay không.

![Tìm quy tắc chặn player.js rồi cho phép trình phát hoạt động trên trang bài học](terminal.gif)

Tôi vừa chặn luôn trình phát của mình. Được cái, tìm ra thủ phạm cũng nhanh.

Nhấn **B** để xem các yêu cầu bị chặn. Dùng phím mũi tên chọn `player.js` rồi nhấn **Enter**. Cuối màn hình có tên bộ lọc và quy tắc đã chặn tệp. Dùng phím mũi tên trái và phải để đọc tiếp quy tắc dài hoặc xem các quy tắc khác cùng áp dụng cho yêu cầu này.

Khi có yêu cầu mới, Resa vẫn hiển thị chi tiết yêu cầu bạn đã chọn cho đến khi yêu cầu đó bị xóa khỏi nhật ký. Nhấn **Page Up** hoặc **Page Down** để chuyển từng trang. Nhấn **Home** để xem yêu cầu mới nhất hoặc **End** để xem yêu cầu cũ nhất. Để theo dõi các yêu cầu mới, nhấn **Enter** để đóng phần chi tiết rồi nhấn **Home**. Nhấn **Tab** hoặc **Shift+Tab** để chuyển qua lại giữa nhật ký và quy tắc cá nhân.

## Sửa resa.conf

Nhấn **E** hoặc gõ `resa config edit`. Resa mở trình soạn thảo bạn chọn trong `$VISUAL` hoặc `$EDITOR`. Nếu bạn chưa đặt biến nào, Resa mở `vi`.

Gõ `resa config init` để tạo [tệp mẫu](../core/resa.conf). Lệnh này giữ nguyên tệp có sẵn. Gõ `resa config` để xem đường dẫn, mặc định trên Linux là `~/.config/resa/resa.conf`.

Tệp cấu hình này không có mục quản lý chứng chỉ gốc và ảnh riêng. Để gỡ chứng chỉ cùng với cài đặt proxy và chế độ khởi động cùng hệ thống, hãy chạy `resa cleanup`. Bạn có thể chọn ảnh riêng trong ứng dụng.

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

Khi tính năng bảo vệ đang bật, lệnh `resa status` hiển thị địa chỉ proxy và máy chủ DNS đang sử dụng. Nếu tiến trình chạy nền đã đóng, lệnh `resa log --json` trả về danh sách trống `[]`. Cả hai lệnh đều giữ nguyên trạng thái của tiến trình.

Gõ `resa autostart on` để tự động bật bảo vệ khi đăng nhập. Nếu bạn chỉ cài phiên bản terminal, Resa sẽ chạy dưới nền. Nếu bạn cũng cài phiên bản có cửa sổ, Resa sẽ hiển thị biểu tượng trong khay hệ thống khi môi trường máy tính hỗ trợ. Gõ `resa autostart` để kiểm tra thiết lập hoặc `resa autostart off` để tắt tính năng tự động khởi động.

Trên Hyprland hoặc môi trường không hỗ trợ thiết lập proxy tự động, gõ `resa on` rồi chạy `resa run curl https://example.org/`. Resa chỉ đặt biến môi trường cho ứng dụng vừa mở và các tiến trình con của ứng dụng đó. Ứng dụng cần hỗ trợ các biến môi trường của proxy.

Nếu dùng Chrome, hãy thoát hoàn toàn khỏi trình duyệt rồi gõ `resa run google-chrome-stable`. Khi bạn tắt rồi bật lại tính năng bảo vệ với chế độ chọn cổng tự động, hãy mở lại ứng dụng bằng `resa run` để nhận địa chỉ mới.

Gõ `resa --help` để xem tất cả các lệnh, hoặc `resa-core --help` để xem các tùy chọn của tiến trình chạy nền.

Đặt `motion = false` để tắt hoạt ảnh. Nhấn **Q** để đóng giao diện terminal. Resa vẫn lọc cho đến khi bạn gõ `resa off`. Nếu chỉ dùng terminal, gõ `resa quit` để thoát hẳn.
