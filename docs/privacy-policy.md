# プライバシーポリシー / Privacy Policy

最終更新日 / Last updated: 2027-01-01

- [日本語](#日本語)
- [English](#english)

---

## 日本語

カードテンプレート工房（Card Template Studio、以下「本アプリ」）は、現場編集長 CALSMASTER のカードテンプレート（`.TPL`）を編集する Windows アプリです。開発者は個人（GitHub: [scottlz0310](https://github.com/scottlz0310)）です。

このポリシーは、v0.1.6 以降に適用します。版によって違う点は、その箇所に書いています。

### 開発者が収集する情報

**開発者は、あなたの情報を収集しません。** 本アプリは、テンプレート、ファイルやフォルダのパス、設定を、開発者や第三者へ送信しません。アカウント、広告、テレメトリ、利用状況の解析、クラッシュレポートの送信はありません。

### 通信

本アプリ自身は、ネットワーク通信を行いません。更新の確認もしません。

v0.2.0 以降は、「ヘルプ」→「バージョン情報…」に、このリポジトリ（GitHub）へのリンクがあります。リンクを押したときだけ、既定のブラウザーで開きます。開いた後の通信は、ブラウザーと GitHub が行います。

ネットワーク上の共有フォルダや、クラウドと同期しているフォルダを選んだ場合の通信は、Windows や同期ソフトが行います。

### テンプレートとパスの処理

- 本アプリは、あなたが選んだ、または起動時の引数で指定した `.TPL` ファイルと TMPEXP フォルダを読み、端末の中だけで処理します。
- テンプレートを書き込むのは、保存または書き出しの操作をしたときだけです。書き込み先は、開いているファイルの場所、または選んだ場所です。
- 起動時の引数 `--screenshot` を指定したときは、画面の画像（PNG）を、指定した場所に保存します。
- 入力欄でのコピー、切り取り、貼り付けには、Windows のクリップボードを使います。
- テンプレートの内容は、設定ファイルに保存しません。診断用のログファイルも作りません。

### 端末に保存する設定

次の項目を、`%APPDATA%\card-template-studio` に、暗号化せずに保存します。

| ファイル        | 項目                                                                                                                                                      | 残る件数         |
| --------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------- |
| `settings.json` | 最後に開いた TMPEXP フォルダのパス                                                                                                                        | 最後の 1 件      |
| `settings.json` | 最後に書き出した先のフォルダのパス                                                                                                                        | 最後の 1 件      |
| `settings.json` | 表示の設定（方眼の表示と間隔、方眼と部品への吸着、既存テンプレートの配置範囲、項目値の見本の表示、テーマ。v0.2.0 より後の版では、見本の日付の形式も含む） | 現在の値         |
| `settings.json` | 最近使った色                                                                                                                                              | 新しい順に 10 色 |
| `data\app.ron`  | ウィンドウの位置、大きさ、表示倍率、最大化と全画面の状態                                                                                                  | 最後の状態       |

フォルダのパスには、Windows のユーザー名や、フォルダ名に付けた工事名などが含まれることがあります。開いたファイルの履歴は保存しません。

これらは、次の起動で前回の状態を引き継ぐためだけに使います。

**Microsoft Store 版（公開の準備中）では、保存先が変わることがあります。** `%APPDATA%\card-template-studio` フォルダがまだない端末では、Windows が、同じ項目をパッケージ専用の領域（`%LOCALAPPDATA%\Packages\<パッケージ名>\LocalCache\Roaming\card-template-studio`）に保存します。Scoop 版などを使っていて、フォルダがすでにある端末では、そのフォルダに保存し、設定を共有します。

### 保持期間、削除、アンインストール

- 設定は、新しい値で上書きされるか、あなたが削除するまで残ります。期限による自動の削除はありません。
- **アンインストールしても、設定は残ります。** winget や Scoop でのアンインストール、または ZIP から展開したフォルダの削除では、`%APPDATA%\card-template-studio` は消えません。
- **Microsoft Store 版で、設定がパッケージ専用の領域にある場合は、アンインストールすると設定も消えます。** `%APPDATA%\card-template-studio` に保存していた場合は、残ります。
- 設定をすべて消すには、本アプリを終了し、下の注意を確かめてから、`%APPDATA%\card-template-studio` フォルダ（Microsoft Store 版では、上のパッケージ専用の領域のフォルダも）を削除します。書き込みの途中で止まったときに残ることがある一時ファイル（`settings.json.*.tmp`）も、一緒に消えます。
- **フォルダを削除する前に、中身を確かめてください。** 本アプリは、保存したテンプレートや書き出したフォルダを、自動では削除しません。ただし、それらを、本アプリを置いたフォルダや `%APPDATA%\card-template-studio` の中に保存した場合は、そのフォルダの削除やアンインストールで一緒に消えることがあります。必要なファイルは、先に別の場所へ移してください。

### あなたができる操作

- 設定の確認: `settings.json` と `app.ron` は、テキストエディターで開けます。
- 設定の削除: 上の手順で、いつでも削除できます。次の起動は、既定の設定で始まります。
- 保存を止める設定は、本アプリにはありません。削除した後も、使うと、また保存されます。

### Windows が扱う情報

本アプリが異常終了したときなどに、Windows の設定によっては、Windows（Windows エラー報告）が Microsoft へ診断情報を送ることがあります。これは Windows の機能で、本アプリが送るものではありません。Windows の「設定」→「プライバシーとセキュリティ」→「診断とフィードバック」で変えられるのは、オプションの診断データを送るかどうかです。オフにしても、必須の診断データ（異常終了に関する基本的な情報を含む）は送られることがあります。取り扱いは、[Microsoft のプライバシーに関する声明](https://privacy.microsoft.com/privacystatement)に従います。

組織の設定で `%APPDATA%` を移動ユーザープロファイルなどで同期している場合は、設定ファイルも、その仕組みによって同期されます。

### ポリシーの変更

扱う情報や取り扱いを変えるときは、その版を公開する前に、このページを更新します。変更の履歴は、[Git の履歴](https://github.com/scottlz0310/card-template-studio/commits/main/docs/privacy-policy.md)で確認できます。

### 問い合わせ

[GitHub Issues](https://github.com/scottlz0310/card-template-studio/issues) へお寄せください。Issue は公開されるので、個人情報や業務のデータは書かないでください。

---

## English

Card Template Studio (カードテンプレート工房, "the app") is a Windows application for editing card templates (`.TPL`) used by CALSMASTER Album Creator. It is developed by an individual (GitHub: [scottlz0310](https://github.com/scottlz0310)).

This policy applies to version 0.1.6 and later. Differences between versions are noted where they apply.

### Information the developer collects

**The developer does not collect any of your information.** The app does not send your templates, file or folder paths, or settings to the developer or any third party. It has no accounts, advertising, telemetry, usage analytics, or crash-report upload.

### Network behavior

The app itself makes no network connections. It does not check for updates.

In version 0.2.0 and later, the version information dialog in the Help menu contains a link to this GitHub repository. The link opens in your default browser only when you click it. Any communication after that is between your browser and GitHub.

If you choose a folder on a network share or a folder synchronized with a cloud service, the resulting communication is performed by Windows or the synchronization software.

### Processing of templates and paths

- The app reads the `.TPL` files and TMPEXP folders that you select or pass as a command-line argument, and processes them only on your device.
- The app writes templates only when you save or export. It writes to the location of the open file or to the location you choose.
- When started with the `--screenshot` argument, the app saves an image (PNG) of its window to the path you specify.
- Copy, cut, and paste in text fields use the Windows clipboard.
- Template contents are never stored in the settings files. The app creates no diagnostic log files.

### Settings stored on your device

The app stores the following items, unencrypted, under `%APPDATA%\card-template-studio`.

| File            | Item                                                                                                                                                                                                                       | What is retained          |
| --------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------- |
| `settings.json` | Path of the last opened TMPEXP folder                                                                                                                                                                                      | Last one only             |
| `settings.json` | Path of the last export destination folder                                                                                                                                                                                 | Last one only             |
| `settings.json` | Display settings (grid visibility and spacing, snapping to the grid and to objects, placement areas of existing templates, sample values, and theme; versions after 0.2.0 also store the date format of the sample values) | Current values            |
| `settings.json` | Recently used colors                                                                                                                                                                                                       | The 10 most recent colors |
| `data\app.ron`  | Window position, size, display scale factor, and maximized and full-screen state                                                                                                                                           | Last state only           |

Folder paths may contain your Windows user name or other names you gave to folders, such as project names. The app does not keep a history of opened files.

These items are used only to restore your previous state the next time you start the app.

**The Microsoft Store version (in preparation) may use a different location.** On a device where the `%APPDATA%\card-template-studio` folder does not exist yet, Windows stores the same items in an area dedicated to the package (`%LOCALAPPDATA%\Packages\<package name>\LocalCache\Roaming\card-template-studio`). On a device where the folder already exists, for example because you have used the Scoop version, the app stores the items in that folder and shares the settings.

### Retention, deletion, and uninstall

- Settings remain until they are overwritten by new values or you delete them. They do not expire automatically.
- **Uninstalling the app does not delete the settings.** Uninstalling with winget or Scoop, or deleting the folder extracted from the ZIP file, leaves `%APPDATA%\card-template-studio` in place.
- **If the Microsoft Store version stored the settings in the area dedicated to the package, uninstalling the app also deletes them.** Settings stored in `%APPDATA%\card-template-studio` remain.
- To delete all settings, close the app, read the caution below, and then delete the `%APPDATA%\card-template-studio` folder (for the Microsoft Store version, also the folder in the area dedicated to the package described above). This also removes any temporary files (`settings.json.*.tmp`) that may remain if a write was interrupted.
- **Check the contents of a folder before you delete it.** The app never deletes your saved templates or exported folders automatically. However, if you saved them inside the folder where the app is placed or inside `%APPDATA%\card-template-studio`, they may be removed together when you delete that folder or uninstall the app. Move any files you need to another location first.

### Your controls

- Review: you can open `settings.json` and `app.ron` in any text editor.
- Delete: you can delete the settings at any time as described above. The app then starts with default settings.
- The app has no option to turn off saving. If you continue to use the app after deleting the settings, they are saved again.

### Information handled by Windows

Depending on your Windows settings, Windows (Windows Error Reporting) may send diagnostic information to Microsoft, for example when the app stops unexpectedly. This is a feature of Windows, not something the app sends. The "Diagnostics & feedback" page under "Privacy & security" in Windows Settings controls only whether optional diagnostic data is sent. Even when it is off, Windows may still send required diagnostic data, which includes basic information about crashes. Microsoft's handling of the data is governed by the [Microsoft Privacy Statement](https://privacy.microsoft.com/privacystatement).

If your organization synchronizes `%APPDATA%`, for example with roaming user profiles, the settings files are synchronized by that mechanism as well.

### Changes to this policy

If the information handled by the app or the way it is handled changes, this page will be updated before that version is released. The change history is available in the [Git history](https://github.com/scottlz0310/card-template-studio/commits/main/docs/privacy-policy.md).

### Contact

Please use [GitHub Issues](https://github.com/scottlz0310/card-template-studio/issues). Issues are public, so do not include personal information or business data.
