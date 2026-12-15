## Mỗi dòng một quy tắc

Rei tự động lưu các thay đổi. Mở **Hoạt động** rồi chọn một yêu cầu để xem quy tắc đã áp dụng.

* `||ads.example.org^` chặn yêu cầu tới tên miền này và các tên miền con.
* `@@||ads.example.org^` cho phép những yêu cầu đó.
* `example.org##.ad-banner` ẩn các phần tử có lớp CSS ad-banner trên trang example.org.
* `! Ngoại lệ tạm thời` là một dòng chú thích.

Yêu cầu được cho phép vẫn đi qua proxy. Để kết nối trực tiếp tới một máy chủ, tạm dừng bảo vệ rồi thêm tên máy chủ vào **Máy chủ bị bỏ qua** trong **Cài đặt**.

## Tài liệu về cú pháp

Rei hỗ trợ một phần cú pháp trong [hướng dẫn của AdGuard](https://adguard.com/kb/general/ad-filtering/create-own-filters) và [bảng tra cứu của Adblock Plus](https://adblockplus.org/filter-cheatsheet).
