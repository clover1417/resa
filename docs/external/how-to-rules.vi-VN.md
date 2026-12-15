## Mỗi dòng một quy tắc

Nhấn **Ctrl+4** để mở **Quy tắc**. Rei tự động lưu thay đổi. Sau khi sửa, tải lại trang rồi tìm tên miền trong **Hoạt động**. Quy tắc bạn viết xuất hiện dưới tên **My rules**.

## Chặn một yêu cầu

Giả sử trang `news.example.org` tải tệp JavaScript sau:

```text
https://ads.example.org/banner.js
```

Để chặn yêu cầu tới máy chủ quảng cáo và các tên miền con, thêm dòng sau:

```text
||ads.example.org^
```

Hai ký tự `||` cho biết vị trí bắt đầu so khớp nằm ở đầu tên miền hoặc đầu một phần của tên miền. Ký tự `^` khớp với dấu phân cách hoặc cuối địa chỉ. Nhờ vậy, quy tắc trên bỏ qua `ads.example.org.uk`.

Nếu chỉ muốn chặn tệp JavaScript, thay dòng trên bằng:

```text
||ads.example.org/banner.js$script
```

Rei cho phép bạn mở liên kết trực tiếp trừ khi quy tắc yêu cầu chặn cả thao tác đó. Để chặn trang bạn tự mở, thêm `$document`:

```text
||example.org^$document
```

## Cho phép nội dung nhúng trên một trang web

Giả sử một bộ lọc chặn trình phát video trên `news.example.org`. Nếu trình phát nằm trong một iframe, thử thêm:

```text
@@||media.example.org^$subdocument,domain=news.example.org
```

`@@` tạo ngoại lệ. `subdocument` giới hạn ngoại lệ trong các tài liệu nhúng. `domain=` xác định trang web chứa khung. Nếu khung xuất hiện nhưng video vẫn không phát được, kiểm tra riêng các yêu cầu tải video, mã JavaScript và ảnh trong **Hoạt động**.

Nút **Cho phép tên miền** thêm dòng `@@||media.example.org^`, áp dụng trên mọi trang web. Hãy xóa dòng này trước khi thử ngoại lệ có phạm vi hẹp hơn.

## Ẩn phần tử trên trang

```text
example.org##.ad-banner
```

Quy tắc này ẩn phần tử có lớp CSS `ad-banner` trên trang web đó. Trình duyệt vẫn có thể gửi yêu cầu tải nội dung của phần tử.

Để kiểm tra xem quy tắc ẩn phần tử dùng chung có làm mất nội dung hay không, thêm `@@||example.org^$generichide` rồi tải lại trang. Các quy tắc riêng của trang web vẫn có hiệu lực. Nếu muốn tạm bỏ qua cả hai nhóm, thay bằng `@@||example.org^$elemhide`. Cả hai ngoại lệ đều giữ nguyên cách lọc yêu cầu mạng. Xóa dòng thử nghiệm khi kiểm tra xong.

## Ghi chú lý do sửa quy tắc

Đặt `!` ở đầu dòng để biến dòng đó thành chú thích. Bạn cũng có thể làm vậy để tạm vô hiệu hóa một quy tắc mà vẫn giữ lại nội dung.

```text
! Trình phát và quảng cáo đã chuyển về cùng một máy chủ.
! ||media.example.org^
||media.example.org/ads/
```

Rei hỗ trợ một phần cú pháp trong [hướng dẫn của AdGuard](https://adguard.com/kb/general/ad-filtering/create-own-filters/) và [bảng tra cứu của Adblock Plus](https://adblockplus.org/filter-cheatsheet).
