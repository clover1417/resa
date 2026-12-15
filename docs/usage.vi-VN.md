## Bật bảo vệ

Ở bước cuối khi thiết lập, chọn **Bật bảo vệ** để bắt đầu lọc hoặc **Hoàn tất** để bật sau. Trong **Tổng quan**, bạn có thể nhấn vào cần gạt màu đỏ, kéo cần gạt lên trên hoặc nhấn **Ctrl+Space**. Khi dòng chữ **Đang bảo vệ** xuất hiện, đoàn tàu bắt đầu chạy.

Rei lọc yêu cầu của những ứng dụng sử dụng proxy hệ thống. Lần đầu khởi động, Rei tải các bộ lọc và có thể yêu cầu quyền cài đặt chứng chỉ gốc. Nhờ chứng chỉ này, Rei có thể đọc yêu cầu HTTPS ngay trên máy trước khi kết nối tới trang web.

## Kiểm tra trình duyệt

Nhấn **Ctrl+4** để mở **Quy tắc**. Thêm `||example.org^$document` vào một dòng riêng. Mở `https://example.org/?rei-check` trong trình duyệt. Bạn sẽ thấy thông báo **Bị chặn bởi Rei**.

Mở **Hoạt động** rồi tìm `example.org`. Nhấn vào yêu cầu đó để xem quy tắc vừa thêm dưới tên **My rules**. Xóa dòng vừa thêm trong **Quy tắc** rồi tải lại trang.

Nếu danh sách trống, xóa nội dung tìm kiếm và bỏ chọn **Chỉ yêu cầu bị chặn**. Kiểm tra xem trình duyệt có dùng proxy hệ thống và có nằm trong phạm vi lọc ở **Cài đặt > Định tuyến ứng dụng** hay không. Thử mở một trang mới vì trình duyệt có thể dùng bản lưu trong bộ nhớ đệm mà không gửi yêu cầu.

## Tìm quy tắc khiến trang web gặp lỗi

Bật bảo vệ rồi tải lại trang. Nhấn vào số lượng **Đã chặn** trên màn hình **Tổng quan** để mở danh sách yêu cầu bị chặn trong **Hoạt động**. Nút **Đã chặn** cạnh tiêu đề **Yêu cầu gần đây** chỉ lọc 30 yêu cầu gần nhất. Khi cửa sổ hẹp, các lựa chọn này nằm trong danh sách thả xuống.

Bạn có thể tìm theo tên miền, tên tiến trình, phương thức HTTP, tên bộ lọc hoặc một phần quy tắc. Nhấn vào một dòng để xem địa chỉ đầy đủ và các quy tắc đã áp dụng. Nếu thấy **My rules**, mở **Quy tắc** và sửa dòng tương ứng. Rei tự động lưu thay đổi. Tải lại trang sau mỗi lần sửa.

Nếu một bộ lọc chặn nhầm nội dung, chọn **Cho phép tên miền**. Với `media.example.org`, Rei sẽ thêm dòng `@@||media.example.org^` vào **Quy tắc**. Ngoại lệ này áp dụng cho tên miền đó và các tên miền con trên mọi trang web. Xóa dòng này để hủy ngoại lệ. Nếu muốn giới hạn ngoại lệ trong một trang web, mở **Quy tắc > Trợ giúp**.

Nút **Cho phép** trên trang thông báo chặn tạo ngoại lệ tạm thời cho quy tắc đã chặn trang. Tắt bảo vệ rồi bật lại để xóa các ngoại lệ tạm thời.

## Trang web hiện bài viết nhưng khung video trống

Nội dung nhúng có thể đến từ một tên miền khác. Chẳng hạn, bài học trên `web.dev` tải ví dụ từ `codepen.io`. Bỏ chọn **Chỉ yêu cầu bị chặn**, tìm tên miền của nội dung nhúng rồi tải lại trang. Cuộn tới ví dụ để trình duyệt bắt đầu tải.

Trạng thái **Đã cho phép** cho biết yêu cầu đã qua bộ lọc. Kết nối đến máy chủ vẫn có thể gặp lỗi. Nếu khung hiển thị lỗi kết nối, mở **Chi tiết kỹ thuật** rồi nhấn **Thử lại**. Nếu nội dung từng xuất hiện rồi biến mất, kiểm tra các quy tắc ẩn phần tử.

## Thay đổi bộ lọc

Mở **Bộ lọc** và tìm theo tên hoặc URL. Thử tắt một bộ lọc, tải lại trang rồi bật bộ lọc đó để so sánh trước khi sửa quy tắc.

Chọn **Thêm bộ lọc** và nhập URL. Chỉ chọn **Đáng tin cậy** nếu bạn tin tưởng nhà phát hành vì bộ lọc đó có thể chạy JavaScript trên trang web. Trình đơn cạnh nút **Thêm bộ lọc** cho phép nhập và xuất danh sách bộ lọc tùy chỉnh dưới dạng JSON.

## Loại trừ một ứng dụng hoặc một máy chủ

Mở **Cài đặt > Định tuyến ứng dụng**, chọn **Lọc mọi ứng dụng trừ các ứng dụng được chọn** rồi nhấn **Thêm ứng dụng**. Chọn tệp thực thi theo **Đường dẫn** trong thông tin yêu cầu. Mở lại ứng dụng để tạo kết nối mới.

Nếu chọn **Chỉ lọc ứng dụng được chọn** và để trống danh sách, Rei sẽ bỏ qua mọi ứng dụng.

Nếu ứng dụng từ chối chứng chỉ của Rei khi kết nối tới một dịch vụ, tắt bảo vệ rồi mở **Cài đặt > Cài đặt proxy > Máy chủ bị bỏ qua**. Nhập mỗi tên máy chủ trên một dòng, ví dụ `service.example.org`. Bỏ phần `https://` và đường dẫn. Bật lại bảo vệ. Ứng dụng sử dụng tập lệnh cấu hình proxy của Rei sẽ kết nối trực tiếp tới máy chủ đó.

## Trang nội bộ không phân giải được tên miền

Trong **Cài đặt > DNS mã hóa**, nhập từng tên miền nội bộ vào một dòng trong **Tên miền dùng DNS hệ thống**. Rei tiếp tục dùng nhà cung cấp đã chọn cho các tên miền khác. Chọn **DNS hệ thống** nếu muốn dùng DNS của hệ thống cho mọi tên miền.

Bạn có thể đổi DNS, cách định tuyến ứng dụng, bộ lọc và quy tắc khi đang bật bảo vệ. Tắt bảo vệ trước khi thay đổi cổng, máy chủ bị bỏ qua hoặc chứng chỉ.

## Phím tắt và chuyển động

**Ctrl+1** đến **Ctrl+5** lần lượt mở Tổng quan, Hoạt động, Bộ lọc, Quy tắc và Cài đặt. **Tab** chuyển sang trang tiếp theo. **Shift+Tab** quay về trang trước. Nhấn **Ctrl+K**, nhập một phần tên lệnh rồi nhấn Enter để thực hiện lệnh.

Trong **Cài đặt > Hiển thị ảnh riêng**, chọn ảnh WebP, GIF hoặc PNG cho **Khi bật** và **Khi tắt**. Rei lưu đường dẫn đến ảnh. Nếu muốn dùng thư mục ảnh, chọn **Mở thư mục** rồi thêm `on.webp` và `off.webp`. Bạn cũng có thể dùng GIF hoặc PNG. Nhấn biểu tượng mũi tên vòng tròn để quay về ảnh trong thư mục.

Tắt **Phát ảnh động** để ảnh đứng yên. Bật **Giảm chuyển động** để dừng cả chuyển động của bầu trời và hiệu ứng chuyển trang.

## Thoát ứng dụng và gỡ chứng chỉ

Nếu máy có khay hệ thống, Rei vẫn chạy khi bạn đóng cửa sổ. Chọn **Thoát Rei** hoặc nhấn **Ctrl+Q** để dừng proxy và thoát ứng dụng.

Để gỡ chứng chỉ, tắt bảo vệ rồi chọn **Cài đặt > Chứng chỉ cục bộ > Gỡ cài đặt CA**. Nếu đã thoát ứng dụng, chạy `rei-core --uninstall-ca` trong thư mục cài đặt. Trên Linux, trình duyệt dùng cơ sở dữ liệu NSS riêng có thể cần công cụ `certutil`.
