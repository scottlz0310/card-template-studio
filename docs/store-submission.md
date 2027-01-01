# Microsoft Store 提出の手順書

カードテンプレート工房を Microsoft Store へ提出するための、掲載情報と手順（[#157](https://github.com/scottlz0310/card-template-studio/issues/157)）。
初回は、Partner Center の画面で手動で提出する。画面の名前や項目は変わることがあるので、画面の表示を優先する。
流れと注意点は、先に公開した [md-peruse の手順書](https://github.com/scottlz0310/md-peruse/blob/main/docs/store-submission.md)に合わせている。

## 1. 提出するもの

GitHub Release に添付された `card-template-studio_<版>.0_x64.msixupload` を出す。手元でビルドし直したファイルは出さない。
WACK に合格した MSIX とシンボルを、リリースのワークフローがまとめたもので、ビルドし直すと、検査したものと別のファイルになる。

1. 提出する版の Release から、`.msixupload`、`.msixupload.sha256`、`wack-report.xml` をダウンロードする。
2. SHA-256 を照合する。

   ```powershell
   $file = Get-Item card-template-studio_*_x64.msixupload
   $expected = (Get-Content "$file.sha256").Split(' ')[0]
   if ((Get-FileHash $file).Hash -eq $expected) { 'OK: 一致' } else { 'NG: 一致しない（提出しない）' }
   ```

3. `wack-report.xml` の `OVERALL_RESULT` が `PASS` であることを確かめる。任意のテスト「Blocked executables」だけは、不合格になることが分かっている。

## 2. 提出前の確認

すべて揃うまで、提出しない。

- [ ] 1 章の照合が済んでいる。
- [ ] Partner Center の予約と、`packaging/Package.appxmanifest.template` の Identity・DisplayName・PublisherDisplayName が一致している（Store ID `9P38P9J59R86`）。
- [ ] プライバシーポリシーの URL を、サインインしていないブラウザーで開ける。
- [ ] 3 章の掲載情報が、提出する版の実際の動作と合っている。
- [ ] 名前の予約の期限が切れていない（2027-01-01 に予約。3 か月以内に提出しないと失効する）。

## 3. 掲載情報

| 項目                 | 内容                                                                                 |
| -------------------- | ------------------------------------------------------------------------------------ |
| 製品名               | カードテンプレート工房                                                               |
| 言語                 | 日本語（ja-JP）のみ                                                                  |
| 価格                 | 無料                                                                                 |
| 市場                 | 日本のみ                                                                             |
| カテゴリ             | 仕事効率化                                                                           |
| 対応する環境         | Windows 11（x64）                                                                    |
| プライバシーポリシー | https://github.com/scottlz0310/card-template-studio/blob/main/docs/privacy-policy.md |
| ウェブサイト         | https://github.com/scottlz0310/card-template-studio                                  |
| サポートの連絡先     | https://github.com/scottlz0310/card-template-studio/issues                           |
| 公開の方法           | 手動（審査に通っても自動では公開しない）                                             |

### 短い説明

```text
現場編集長 CALSMASTER のアルバムで使うカードテンプレート（.TPL）を、画面で見ながら編集できるアプリです。
```

### 説明

```text
カードテンプレート工房は、現場編集長 CALSMASTER のアルバム作成ツールで使うカードテンプレート（.TPL）を、画面で見ながら編集するアプリです。写真枠や項目の位置、文字、枠線を、ミリ単位で整えられます。

■ 使い方
1. CALSMASTER の「カード」メニューの「テンプレートのエクスポート」で、TMPEXP フォルダを作ります。
2. このアプリで TMPEXP フォルダを開き、テンプレートを編集します。新しく作ることもできます。
3. 「本体用に書き出す」で保存し、CALSMASTER の「テンプレートのインポート」で取り込みます。

■ 安心して使うために
・テンプレートは、端末の中だけで処理します。外部へ送信しません。
・アカウントの登録は要りません。広告もありません。
・編集は「元に戻す」で取り消せます。

■ ご注意
・取り込んで使うには、現場編集長 CALSMASTER が別に必要です。Ver.25 で、取り込みと見た目を確かめています。
・編集するのはテンプレートだけです。アルバムや写真は、読み書きしません。
・本アプリは、個人が開発した非公式のツールです。現場編集長 CALSMASTER の開発元とは関係がありません。本アプリについてのお問い合わせは、サポートの連絡先へお願いします。
```

### 機能の一覧

1 行を 1 項目として入力する。行頭の記号は、Store が付けるので入力しない。

```text
写真枠・項目名・項目値・表組を、マウスで配置
是正前後写真の配置を、項目と行数を選んで作成
参考図・施工管理値・図形・矢印の追加
位置と大きさを、0.1 mm 単位の数値で指定
方眼やほかの部品に吸着する、整列と均等配置
文字、色、枠線の書式の変更
見本の文字を表示し、枠に収まるかを確認
項目名の一括変更
TMPEXP フォルダの読み込みと書き出し
```

### 検索キーワード

最大 7 個。

工事写真、CALSMASTER、現場編集長、電子納品、写真台帳、テンプレート、TPL

### スクリーンショット

[`docs/assets/store/`](assets/store/) の 3 枚を、この順で使う。

1. `screenshot1.png`: TMPEXP フォルダのテンプレートを一覧から選んで編集
2. `screenshot2.png`: 表組・参考図・図形・矢印を組み合わせて配置
3. `screenshot3.png`: 是正前後写真のテンプレート

撮り直すときは、`card-template-studio.exe --screenshot <PNG> <TPL または TMPEXP>` を使う（利用者の設定は書き換えない）。
見本のテンプレートだけを使い、画面に個人名・業務のデータ・ユーザー名を含むパスが写っていないことを確かめる。

## 4. 審査担当者への説明

### Notes for certification

左のメニューの「追加のテスト情報」に、英語で入力する。

```text
Card Template Studio is a layout editor for photo-card templates (.TPL files) used by CALSMASTER, a Japanese construction-photo management application. CALSMASTER is NOT required to test this app. The user interface is in Japanese only.

No account, sign-in, or network connection is required.

How to test:
1. Launch the app.
2. Press Ctrl+N, enter any template name, and confirm the dialog. A new card with a photo frame and a table appears.
3. Click an item and drag it. Its position and size appear in the right panel. Press Ctrl+Z to undo.
4. Press Ctrl+S and save the template to any folder.
5. Press Ctrl+O and open the saved .TPL file.

The app uses runFullTrust because it is a packaged classic desktop (Win32) application written in Rust. It reads and writes only the template files and folders that the user selects, and its own settings. It makes no network connections. A link in the About dialog opens the project page in the default browser only when the user clicks it.
```

### Restricted capabilities（`runFullTrust`）

パッケージのアップロード後に入力欄が出た場合に、英語で入力する（md-peruse の初回では、欄は出なかった）。

```text
Card Template Studio is a packaged classic desktop (Win32) application launched through the Windows.FullTrustApplication entry point. It cannot start without runFullTrust. The process runs at medium integrity as the signed-in user, reads and writes only the .TPL files and folders that the user selects, and stores its own settings. It has no background service, does not start with Windows, installs no drivers, starts no other programs, and makes no network connections. Clicking the link in the About dialog opens the project page in the default browser.
```

## 5. 初回の提出

1. Partner Center でアプリを開き、新しい申請を作る。
2. 価格と市場: 無料、日本だけを選ぶ。
3. プロパティ: カテゴリ、プライバシーポリシーの URL、ウェブサイト、サポートの連絡先を入力する。個人情報は収集しないと答える。
4. 年齢区分: 質問票に答える（アプリの種類は「その他のすべてのアプリの種類」）。
5. パッケージ: `.msixupload` をアップロードし、検証の完了を待つ。Identity、版、x64、`runFullTrust` だけであることと、警告・エラーを確かめる。エラーや、理由の分からない警告があれば、提出せずに直す。
6. ストア掲載情報: 日本語の掲載に、3 章の内容を入力する。製品名は「カードテンプレート工房」を選ぶ。
7. 申請オプション: 公開の方法は手動（「今すぐ公開」を選ぶまで公開しない）にする。4 章の説明を入力する。
8. 内容を見直し、提出する。

審査に通ったら、掲載の表示を確かめてから、手動で公開する。公開の後に、README の導入方法に Store を追記する。

## 6. 提出の記録

| 提出日 | 版  | `.msixupload` の SHA-256 | 結果 |
| ------ | --- | ------------------------ | ---- |
