## Bật và tạm dừng bảo vệ

Nhấn vào công tắc, chọn **Bật bảo vệ** hoặc nhấn **Ctrl+Space**. Rei tải các bộ lọc rồi khởi động proxy trên máy. Khi bạn tắt bảo vệ, Rei giữ các quy tắc đã biên dịch trong bộ nhớ tối đa năm phút. Khi bạn bật lại, Rei sử dụng lại các quy tắc nếu các bộ lọc còn hạn, bạn chưa thay đổi bộ lọc hoặc quy tắc và chưa thêm ngoại lệ tạm thời. Lần đầu bật bảo vệ, Rei có thể yêu cầu quyền cài đặt chứng chỉ để lọc lưu lượng HTTPS.

Chọn **Tắt bảo vệ** để ngừng lọc. Bạn cũng có thể kéo công tắc lên để **BẬT** hoặc kéo xuống để **TẮT**. Nếu máy có khay hệ thống, Rei vẫn chạy khi bạn đóng cửa sổ. Chọn **Thoát Rei** để dừng proxy và đóng ứng dụng.

## Kiểm tra trang web bị lỗi

Trong **Yêu cầu gần đây**, kết quả xử lý nằm cạnh từng tên miền. Chọn **Đã chặn** để xem các yêu cầu vừa bị chặn hoặc **Tất cả** để bỏ bộ lọc. Khi cửa sổ thu nhỏ, các lựa chọn này nằm trong danh sách thả xuống. Nhấn vào một dòng để xem chi tiết.

Để xem các yêu cầu trước đó, chọn số lượng yêu cầu **Đã chặn** phía trên danh sách. Tìm tên miền của trang web rồi mở một yêu cầu để xem quy tắc và bộ lọc đã chặn yêu cầu đó. Chọn **Cho phép tên miền** để thêm ngoại lệ. Để chặn lại, hãy xóa dòng tương ứng trong **Quy tắc**.

Đối với nội dung nhúng, Rei bỏ qua quy tắc trong danh sách đã đăng ký nếu quy tắc chỉ dựa vào loại phần tử hoặc kích thước. Rei vẫn áp dụng các quy tắc dựa vào tên miền, địa chỉ URL và dấu hiệu quảng cáo. Ngoại lệ `$generichide` bỏ qua các quy tắc ẩn phần tử dùng chung và giữ lại các quy tắc riêng của trang web. Ngoại lệ `$elemhide` bỏ qua cả hai nhóm. Hai ngoại lệ này không thay đổi cách lọc yêu cầu mạng. **Đã cho phép** nghĩa là Rei đã chuyển tiếp yêu cầu. Nếu kết nối bị gián đoạn, nhấn **Thử lại** trong khung để tải lại nội dung nhúng.

Bạn có thể đổi máy chủ DNS, cách định tuyến ứng dụng, bộ lọc và quy tắc khi đang bật bảo vệ. Rei dùng máy chủ DNS mới cho các truy vấn tiếp theo và áp dụng cách định tuyến mới cho các kết nối tiếp theo. Hãy tạm dừng bảo vệ trước khi thay đổi cổng, danh sách máy chủ bị loại trừ hoặc chứng chỉ.

## Phím tắt

* **Ctrl+K** mở bảng lệnh. Nhập một phần tên lệnh rồi nhấn Enter.
* **Tab** chuyển sang trang tiếp theo. **Shift+Tab** quay về trang trước.
* **Ctrl+1** đến **Ctrl+5** chuyển qua năm trang.
* **Ctrl+Q** thoát Rei.

## Ảnh riêng và chuyển động

Trong **Cài đặt**, bật **Hiển thị ảnh riêng**. Chọn **Khi bật** hoặc **Khi tắt** rồi chọn tệp WebP, GIF hoặc PNG. Chọn kích thước và khung ảnh rồi quay lại **Tổng quan**. Rei lưu đường dẫn đến ảnh nên bạn cần giữ tệp ở vị trí đã chọn.

Nếu bạn muốn dùng thư mục ảnh, chọn **Mở thư mục** và thêm hai tệp **on.webp** và **off.webp**. Bạn cũng có thể dùng GIF hoặc PNG. Nhấn biểu tượng mũi tên vòng tròn cạnh ảnh đã chọn để dùng lại ảnh trong thư mục.

Tắt **Phát ảnh động** để giữ ảnh đứng yên. Khi bạn tắt bảo vệ, tàu dừng ở ga. Bật **Giảm chuyển động** để dừng toàn bộ hiệu ứng.

## Gỡ chứng chỉ

Tạm dừng bảo vệ và chọn gỡ chứng chỉ trong **Cài đặt**. Bạn cũng có thể thoát Rei rồi chạy lệnh **rei-core --uninstall-ca** trong thư mục ứng dụng.
