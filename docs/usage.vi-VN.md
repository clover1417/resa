## Bật bảo vệ

Trong **Tổng quan**, nhấn vào cần gạt màu đỏ hoặc nhấn **Ctrl+Space**. Đợi đến khi thấy **Đang bảo vệ**. Lần đầu chạy, resa tải các bộ lọc và có thể yêu cầu cài chứng chỉ gốc để đọc yêu cầu HTTPS ngay trên máy. Resa lọc các ứng dụng dùng proxy hệ thống.

## Vì sao video không phát?

Trang tôi dùng để thử có mỗi một tệp javascript. Tôi chặn luôn tệp đó. Mở yêu cầu bị chặn, nhìn xuống dòng **My rules** là biết ai viết quy tắc.

![Xem cách tìm quy tắc đã chặn player.js và cho phép tải lại tệp](block-demo.vi-VN.gif)

Nhấn vào số **Đã chặn** để mở **Hoạt động**. Tìm theo tên miền hoặc tên tiến trình rồi nhấn vào dòng màu đỏ. Nếu bạn tự viết quy tắc đó, nhấn **Ctrl+4** để mở **Quy tắc**, sửa dòng tương ứng rồi tải lại trang. Resa tự động lưu khi bạn sửa.

Nút **Cho phép tên miền** thêm một ngoại lệ vào **Quy tắc**. Ví dụ, `@@||media.example.org^` cho phép cả tên miền này lẫn các tên miền con trên mọi trang web. Xóa dòng đó để hủy ngoại lệ. Nếu chỉ muốn cho phép một tệp trên một trang web, xem **Quy tắc > Trợ giúp**.

Nút **Cho phép** trên trang thông báo chặn chỉ có tác dụng tạm thời. Tắt bảo vệ rồi bật lại để xóa ngoại lệ.

## Khung nội dung vẫn trống

Bỏ chọn **Chỉ yêu cầu bị chặn**. Chẳng hạn, nếu bài học trên web.dev thiếu ví dụ của codepen, hãy tìm `codepen.io` trong **Hoạt động**. Tải lại bài học rồi cuộn tới ví dụ. Trình duyệt có thể đợi đến lúc đó mới tải nội dung.

**Đã cho phép** nghĩa là yêu cầu đã qua bộ lọc. Nếu khung báo lỗi kết nối, mở **Chi tiết kỹ thuật** rồi nhấn **Thử lại**.

Nếu nội dung hiện lên rồi biến mất, nguyên nhân có thể là một quy tắc áp dụng lên trang. Thêm `@@||example.org^$elemhide` vào **Quy tắc** để resa thôi ẩn phần tử trên trang web đó, hoặc `@@||example.org^$jsinject` để resa thôi chạy script trong trang. Tải lại trang sau mỗi lần thử.

## Danh sách yêu cầu trống

Thêm dòng sau vào **Quy tắc**:

```text
||example.org^$document
```

Mở `https://example.org/?resa-check` trong trình duyệt. Khi thấy **Bị chặn bởi Resa**, xóa dòng vừa thêm rồi tải lại trang. Nếu **Hoạt động** vẫn trống, xóa nội dung tìm kiếm, kiểm tra **Cài đặt > Định tuyến ứng dụng** và xem trình duyệt có dùng proxy hệ thống hay không.

## Thay đổi bộ lọc

Mở **Bộ lọc**, tìm theo tên hoặc URL. Tắt một bộ lọc, tải lại trang rồi bật lại bộ lọc đó để so sánh.

Chọn **Thêm bộ lọc** rồi nhập URL. Bộ lọc nào cũng có thể chặn yêu cầu, ẩn phần tử và chạy các scriptlet có sẵn trong resa. Bộ lọc được đánh dấu **Đáng tin cậy** còn có thể thêm javascript và CSS của riêng nó vào trang web và dùng các scriptlet `trusted-`. Chỉ cấp quyền này nếu bạn tin tưởng nhà phát hành. Bộ lọc phải được tải qua HTTPS để không ai sửa được nội dung trên đường truyền. Nếu ở phiên bản cũ bạn đã tin cậy một bộ lọc `http://`, resa vẫn giữ các quy tắc chặn, tắt javascript và CSS riêng của bộ lọc đó rồi thông báo cho bạn một lần. Quy tắc bạn tự viết trong **Quy tắc** luôn được tin cậy.

Trình đơn bên cạnh cho phép nhập và xuất danh sách bộ lọc tùy chỉnh dưới dạng JSON. Bộ lọc vừa nhập có thể chặn quảng cáo ngay, nhưng chỉ được chạy javascript và thêm CSS của riêng nó sau khi bạn chọn **Cấp quyền**. Điều này vẫn áp dụng khi tệp JSON ghi rằng bộ lọc đáng tin cậy.

## Đặt ngoại lệ cho ứng dụng hoặc dịch vụ

**Ứng dụng:** Mở **Cài đặt > Định tuyến ứng dụng**, chọn **Lọc mọi ứng dụng trừ các ứng dụng được chọn** rồi nhấn **Thêm ứng dụng**. Chọn tệp thực thi theo **Đường dẫn** trong **Hoạt động**. Mở lại ứng dụng để tạo kết nối mới. Nếu chọn **Chỉ lọc ứng dụng được chọn** và để trống danh sách, resa sẽ bỏ qua mọi ứng dụng.

**Máy chủ:** Nếu ứng dụng từ chối chứng chỉ của resa, tắt bảo vệ rồi mở **Cài đặt > Cài đặt proxy > Máy chủ bị bỏ qua**. Nhập mỗi tên máy chủ trên một dòng, ví dụ `service.example.org`. Bỏ phần `https://` và đường dẫn. Bật lại bảo vệ. Nhiều ngân hàng, ví điện tử, trình quản lý mật khẩu và trang đăng nhập [đã có sẵn trong danh sách](https://github.com/clover1417/resa/blob/qt-ui/internal/sysproxy/exclusions/common.txt). Ứng dụng dùng tập lệnh cấu hình proxy của resa sẽ kết nối trực tiếp tới máy chủ đó.

**DNS nội bộ:** Nếu không truy cập được trang nội bộ bằng tên miền, thêm tên miền đó vào **Cài đặt > DNS mã hóa > Tên miền dùng DNS hệ thống**. Resa vẫn dùng nhà cung cấp đã chọn cho các tên miền khác.

## Phím tắt và chuyển động

**Ctrl+1** đến **Ctrl+5** lần lượt mở Tổng quan, Hoạt động, Bộ lọc, Quy tắc và Cài đặt. **Tab** và **Shift+Tab** chuyển sang trang tiếp theo hoặc quay về trang trước. **Ctrl+K** mở trình đơn lệnh.

Trong **Cài đặt > Hiển thị ảnh riêng**, chọn ảnh WebP, GIF hoặc PNG cho **Khi bật** và **Khi tắt**. Bạn cũng có thể chọn **Mở thư mục** rồi thêm `on.webp` và `off.webp`. Nhấn biểu tượng mũi tên vòng tròn để dùng lại ảnh trong thư mục.

Tắt **Phát ảnh động** để ảnh đứng yên. Bật **Giảm chuyển động** để dừng chuyển động của bầu trời và tắt hiệu ứng chuyển trang.

## Thoát ứng dụng và gỡ chứng chỉ

Nếu máy có khay hệ thống, resa vẫn chạy khi bạn đóng cửa sổ. Nhấn **Ctrl+Q** để dừng proxy và thoát ứng dụng.

Để gỡ chứng chỉ, tắt bảo vệ rồi chọn **Cài đặt > Chứng chỉ cục bộ > Gỡ cài đặt CA**. Nếu muốn gỡ hẳn resa, hãy thoát ứng dụng rồi chạy `resa cleanup` trước. Lệnh này cũng khôi phục cài đặt proxy và tắt chế độ khởi động cùng hệ thống. Trên linux, trình duyệt dùng cơ sở dữ liệu NSS riêng có thể cần công cụ `certutil`.
