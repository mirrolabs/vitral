<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# Tóm tắt Thỏa thuận Cấp phép cho Người đóng góp (CLA)

> **Bản tóm tắt này chỉ để hỗ trợ. Thỏa thuận có giá trị ràng buộc là văn bản tiếng Anh trong [CLA.md](../../CLA.md); nếu có khác biệt, văn bản tiếng Anh được áp dụng.**

Ngôn ngữ khác: [English](README.md) · [Español](es.md) · [Português](pt.md) · [Français](fr.md) · [Deutsch](de.md) · [Italiano](it.md) · [Nederlands](nl.md) · [Polski](pl.md) · [Русский](ru.md) · [Українська](uk.md) · [Türkçe](tr.md) · [简体中文](zh.md) · [繁體中文](zh-TW.md) · [日本語](ja.md) · [한국어](ko.md) · [Bahasa Indonesia](id.md) · **Tiếng Việt** · [हिन्दी](hi.md)

Thỏa thuận Cấp phép cho Người đóng góp (CLA) của Vitral được dẫn xuất từ Individual Contributor License Agreement V2.2 của Apache Software Foundation, một văn bản tiêu chuẩn được dùng rộng rãi. Nó chỉ khác bản gốc ở những điểm được liệt kê trong phần cuối: chủ yếu là Mirrolabs, đơn vị duy trì Vitral, thay cho Quỹ. Bạn chấp nhận nó một lần, trước khi pull request đầu tiên của bạn được hợp nhất.

## Bạn cấp những gì, và vì sao

- Giấy phép quyền tác giả đối với các đóng góp của bạn, cho Mirrolabs và cho bất kỳ ai nhận phần mềm do Mirrolabs phân phối: để sao chép, tạo tác phẩm phái sinh, trình bày và trình diễn công khai, cấp phép lại và phân phối chúng. Giấy phép này vĩnh viễn, toàn cầu, không độc quyền, miễn phí và không thể hủy ngang.
- Giấy phép sáng chế với cùng điều kiện, giới hạn ở các yêu cầu bảo hộ sáng chế của bạn mà đóng góp của bạn tất yếu vi phạm, riêng nó hoặc khi kết hợp với tác phẩm mà nó được gửi tới. Giấy phép này chấm dứt đối với bất kỳ ai khởi kiện cho rằng đóng góp của bạn hoặc tác phẩm đó vi phạm một sáng chế.

Một trao đổi mà bạn đánh dấu rõ ràng bằng văn bản là “Not a Contribution” thì không phải là đóng góp.

Vì sao: Mirrolabs cung cấp Vitral theo AGPL và cả theo giấy phép thương mại ([LICENSING.md](../../LICENSING.md)). Mirrolabs yêu cầu giấy phép này, bao gồm quyền cấp phép lại, để có thể làm như vậy với đóng góp của bạn.

## Những gì bạn giữ lại

Ngoài giấy phép này, bạn giữ mọi quyền, quyền sở hữu và lợi ích đối với các đóng góp của mình, kể cả quyền tác giả, và có thể dùng chúng cho bất kỳ mục đích nào khác.

## Những gì bạn xác nhận

- Bạn có quyền hợp pháp để cấp giấy phép này. Nếu chủ lao động của bạn có quyền đối với những gì bạn tạo ra, bạn đã được họ cho phép, họ đã từ bỏ các quyền đó, hoặc họ đã ký một CLA dành cho doanh nghiệp với Mirrolabs.
- Mỗi đóng góp là sáng tạo gốc của bạn, và bạn nêu đầy đủ chi tiết về mọi giấy phép của bên thứ ba hoặc hạn chế khác mà bạn biết. Tác phẩm không phải của bạn có thể được gửi riêng, tách khỏi các đóng góp của bạn, được đánh dấu “Submitted on behalf of a third-party: [named here]”, kèm đầy đủ chi tiết về nguồn gốc và giấy phép.
- Bạn sẽ báo cho Mirrolabs nếu biết những sự việc khiến các tuyên bố này không còn chính xác.
- Bạn không bắt buộc phải hỗ trợ các đóng góp của mình. Trừ khi pháp luật yêu cầu hoặc có thỏa thuận bằng văn bản, bạn cung cấp chúng “nguyên trạng”, không kèm bảo đảm.

## Cách ký

1. Mở pull request của bạn. Bot CLA sẽ bình luận trong đó kèm liên kết tới thỏa thuận.
2. Đọc thỏa thuận, rồi trả lời trong pull request bằng chính xác câu tiếng Anh này: bot chỉ nhận ra nó khi đúng từng chữ.

   ```text
   I have read the CLA Document and I hereby sign the CLA
   ```

3. Một lần là đủ: các pull request sau sẽ không hỏi lại. Bình luận `recheck` để chạy lại bước kiểm tra.

Bot nhận ra bạn qua địa chỉ email trong các commit của bạn, địa chỉ này phải có trong tài khoản GitHub của bạn. Bot ghi lại công khai, trên nhánh `cla-signatures` của kho mã, tên người dùng và ID GitHub, pull request, bình luận của bạn và ngày.
