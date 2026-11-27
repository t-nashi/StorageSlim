# AI 作業引き継ぎ

## 2026-10-04 画像の表示方向維持を実装

- 最初は改善可否の調査依頼だったが、実 JPEG 提供後にユーザーが実装と JPEG 以外の対応形式への改善を依頼した。
- 原因は EXIF の回転を画素へ適用せずにメタデータを削除していたこと。元写真は6192×4128 / Orientation=8、旧出力は1500×1000 / Orientation なし。
- `src-tauri/src/lib.rs` で、JPEG / PNG / WebP / PSD の EXIF の回転・鏡像を、削除設定でもリサイズ前に画素へ反映する。保持する EXIF は通常向きへ正規化し、二重回転を防ぐ。
- 入力一覧・リサイズ基準・結果一覧の寸法も表示方向へ統一した。静止画の出力実寸は処理関数から返すため、AVIF 再読込失敗でも入力寸法へ戻らない。
- HEIC / HEIF は `heif-oxide` がコンテナの回転・鏡像を適用済み。追加回転せず、合成した irot / imir 付き素材で検証した。GIF のアニメーション経路は従来どおり。AVIF 入力の一時停止も継続する。
- `src-tauri/src/orientation_tests.rs` に、8方向・両バイトオーダー・メタデータ3設定・対応入力4形式、出力5形式のリサイズ、HEIC / HEIF の回転・反転、不正 EXIF、コピー時の表示寸法を検証するテストを追加した。
- `cargo test --lib`: 66件成功、実写真テスト1件は通常実行では ignore。実写真テストは環境変数指定で別途実行し成功した。
- AVIF 出力15ケースは外部の AVIF 対応 Pillow で寸法と特徴点の画素を確認した。Rust の AVIF 入力デコーダでは検証できない。
- 実写真のメタデータ3設定すべてで1000×1500に正立。削除は向きタグなし、他2設定は Orientation=1。削除設定の生成 JPEG を画像として開いて目視も確認した。
- 実写真をリポジトリへ追加していない。検証出力は Git 対象外の `src-tauri/target/orientation-check/mode-0`（削除）、`mode-1`（撮影日のみ）、`mode-2`（保持）にある。
- 検証の再現方法は `docs/verification-guide.md`、仕様は `docs/requirements.md`、判断は `docs/decision-log.md` の D-26 に記録。README とメタデータのヘルプ文も更新した。
- Windows で実写真テストの実行中に同じテスト EXE を再リンクすると LNK1104 になる。テスト終了後に再実行して成功を確認した。
- `npm run tauri build` 成功（TypeScript / Vite、Rust release、Windows NSIS / MSI）。修正版は `src-tauri/target/release/bundle/nsis/StorageSlim_0.1.0_x64-setup.exe` と `src-tauri/target/release/bundle/msi/StorageSlim_0.1.0_x64_en-US.msi`。インストールは未実施。
- 同日、ユーザーが起動中の修正版アプリで生成した WebP の削除／保持2設定を提供した。両方1000×1500で正立し、復号した RGB 全画素が一致。削除設定は EXIF なし（90,142 byte）、保持設定は EXIF 49,830 byte / Orientation=1（139,998 byte）。実アプリでの JPEG → WebP の表示方向維持も確認できた。
- 2026-10-08、修正・テスト・仕様書を `6fdcc49`、共有ルール・引き継ぎ記録を `a9db4b3` にコミットした。両方とも `origin/feature/psd-input` に反映済み。

## 2026-11-27 macOS アプリを再ビルド

- リモートと同じ `feature/psd-input` の `a9db4b3` から、`npm ci` と `npm run tauri build -- --bundles app` で Apple Silicon 向けの `src-tauri/target/release/bundle/macos/StorageSlim.app` を再生成した。既存の FFmpeg / ffprobe 9.0.1 を同梱した。
- 生成したバンドルからアプリが起動し、同梱の FFmpeg / ffprobe が動作することを確認した。画像の表示方向に関する Rust テストは5件成功、実写真を指定する1件は対象外。
- 同じバンドルのGUIで「フォルダ追加」から検証用の画像を読み込み、「PNG」「リサイズ変更なし」「メタデータを削除する」で変換した。`samples/input/sample-psd.psd` と `samples/input/sample-psd-rle.psd` は各160×90で出力され、ImageMagickで読んだPSDの統合画像と全画素が一致した。16bit/チャンネルとCMYKのPSDには非対応の理由が表示された。
- `samples/input/sample-photo.jpg` を加工し、画素寸法480×720 / EXIF Orientation=8 のJPEGを用意した。同じGUI設定で720×480のPNGを出力し、EXIFチャンクがなく、ImageMagickで正しい向きに自動回転した参照画像と向きが一致することを確認した。検証後はGUIの設定と一覧を元に戻した。

## 2026-11-27 JPEGの容量増加とCLIの実現性を調査

### JPEGの実測

- 1200×630のJPEG 19枚で、GUIの「オリジナル維持・リサイズ変更なし・メタデータ削除・JPEG品質80」を再現した。元画像合計909,466バイトに対し、出力合計1,299,158バイト（+42.85%）。19枚とも増加し、同じRust処理を使ったCLI試作の出力はGUIの出力と全件バイト一致した。
- 元画像は全件プログレッシブJPEG・4:2:0。全スキャンを調べ、元画像にAPP・COMセグメントが無いことを確認した。現行の `image` 0.25.10による出力はベースラインJPEG・4:4:4で標準ハフマン表を使う。元画像と出力の量子化表も異なる。品質80はエンコーダへの指定で、容量上限ではない。
- 同じ19枚で、現行JPEG品質75 / 70 / 65 / 60はいずれも全件増加し、合計は順に+33.14% / +26.66% / +19.93% / +13.85%。現行WebP品質80は553,036バイト（-39.19%）で全件減少。メタデータを「保持する」に変えたJPEG品質80では、全件が元ファイルコピーに戻り、容量と内容が元画像と一致した。
- libjpeg-turbo 3.2.0で比較した。GUI出力をハフマン最適化すると元画像比+25.28%。元画像から品質80・ハフマン最適化付きベースラインで再圧縮すると4:4:4で+25.66%、4:2:0で+1.76%。品質80・4:2:0・ハフマン最適化・プログレッシブで894,678バイト（-1.63%、13枚減少・6枚増加）。品質75の同構成は832,856バイト（-8.42%、全件減少）。元画像の係数を再量子化せず `jpegtran -copy none -optimize -progressive` で再構成した場合は、復号画素が全件一致したが+4.74%になった。非可逆の候補は容量のみ比較し、画質は未評価。
- 現行の `can_fall_back_to_source_copy` は「オリジナル維持・実寸変更なし・メタデータ保持」の場合に限って増加時のコピーを許す。削除・撮影日のみ・向き補正の契約を守るため、無条件にコピーへ戻す案は採らない。改善候補は、指定をすでに満たす元JPEGの再利用、設定に沿った係数ベースのメタデータ除去、4:2:0と最適化を選べるエンコーダ、容量増加時に理由付きで出力を見送る選択肢。出力を見送る場合は明示したリサイズ・形式変換との優先順位を定義する。今回の実ファイル・出力・ファイル名は共有記録へ含めていない。

### CLIの試作

- macOS Apple Siliconで、`src-tauri/src/lib.rs` と `src-tauri/src/video.rs` の一時コピーからTauriコマンドとGUI起動を外し、進捗通知をコールバックへ置き換えた。入力探索・変換・出力の処理を使い、TauriとWebViewの依存なしで画像・動画のCLI試作をビルドした。
- 画像はGUIと同じJPEG出力のほか、正常1件と不正・対象外2件を同時に入力し、成功分の保存、スキップ理由、終了コード1を確認した。動画は既存の同梱FFmpeg / ffprobeを指定し、合成動画を320×180のMP4（H.264）とWebM（VP9）へ変換した。ffprobeで各コーデックと寸法を照合し、VP9でファイル内進捗通知、両形式で一時ファイルの片付けを確認した。
- 製品化する場合は、GUIとコンソール用CLIでRustの処理を共用し、GUIはTauriイベント、CLIは標準エラーへの進捗・標準出力への結果・終了コードで通知する。GUIの設定はWebViewのlocalStorageにあるため、CLIの引数や設定ファイルの既定値は共通側で定義する。GUIのWindowsリリース実行ファイルはWindowsサブシステム指定なので、コンソール用バイナリを別にする構成が扱いやすい。
- 製品コードは未変更。Windowsでの実行・配布、CLI起動時のFFmpeg探索、Ctrl+Cの中断処理、上書き指定時の入力と出力の同一パス対策は正式対応時の確認事項。現行コードの `cargo test --offline --locked --manifest-path src-tauri/Cargo.toml --lib` は66件成功・1件ignore。

## 2026-11-27 JPEGの再利用と画像・動画CLIを実装

- `src-tauri/src/jpeg.rs` は、プログレッシブJPEGのスキャン間も含む全マーカーとEOIまでを確認する。標準密度・サムネイルなしのJFIFと画像構造だけなら削除済みと判定する。APP・COM・末尾データ・不明な構造があれば、元データは再利用しない。
- `src-tauri/src/lib.rs` は、メタデータ削除・JPEGからJPEG・実寸と表示方向の変更なし・再圧縮で容量増加の場合にこの判定を使う。オリジナル維持とJPEG明示指定の両方が対象。判定に使ったバイト列を出力し、コピーの理由を結果に表示する。EXIF付きでは向き補正と削除、寸法変更の指定時はリサイズを維持する。
- `src-tauri/cli` に `storageslim-cli` を追加した。`cargo build --locked --release --manifest-path src-tauri/cli/Cargo.toml` でGUI依存なしにビルドする。GUIもCLIも同じ入力探索、画像・動画バッチ、出力処理を使用する。GUIはTauriイベント、CLIは標準出力の結果JSON、標準エラーの進捗と終了コードで通知する。
- 両モードは完成した一時ファイルを出力名に移す。明示上書きで別の入力ファイルと衝突した場合だけ拒否し、処理中の入力自身への明示上書きは一時ファイル経由で確定する。番号付き出力時は同名ファイルを上書きしない。動画CLIのFFmpeg探索はGUIと共通で、PATHや `--ffmpeg` を利用できる。
- macOS Apple Siliconで、問題のJPEG 19枚を品質80で再処理し、オリジナル維持・JPEG明示指定とも全件が元データとバイト一致した（合計909,466バイト）。CLIの画像リサイズ、連番出力、混在入力での終了コード、動画の再帰変換（H.264 / VP9）、画像と動画のCtrl+Cを確認した。画像では処理中の1枚を保存し、動画では処理中の一時出力を破棄して、どちらも終了コード130になった。
- 最終版でCLIのreleaseビルドと `npm run tauri build -- --bundles app` が成功した。`cargo test --offline --locked --manifest-path src-tauri/Cargo.toml --workspace --all-features` は70件成功・実写真テスト1件ignore。
- GUIとCLIの利用手順は `README.md`、JPEGの仕様は `docs/decision-log.md` の D-27、確認手順は `docs/verification-guide.md` に記録した。Windowsでのビルド・実行は未確認。

### macOS版のGUIから再検証

- 2026-11-27、再ビルドした `src-tauri/target/release/bundle/macos/StorageSlim.app` を起動し、問題が出たJPEG 19枚を画面から処理した。オリジナル維持、リサイズ変更なし、メタデータ削除、JPEG品質80、両タイムスタンプ引き継ぎON、上書きOFF、デコード上限512 MB。
- GUIは19/19件完了、合計 `Saved: 0 B` と表示し、全件の状態欄に元ファイルをコピーした理由が表示された。元画像・検証出力・修正前出力のファイル名集合が一致し、検証出力は元画像と全件バイト一致。元画像と検証出力はそれぞれ909,466バイト、修正前の出力は1,299,158バイトだった。検証後はGUIの入出力先を元に戻し、結果一覧を画面に残した。

## 2026-11-27 Windows CLI検証の引き継ぎ

- JPEG修正は `e3342c2`、画像・動画CLI追加は `980f487`。Windows実機での検証は未実施。`docs/windows-cli-handoff.md` に引き継ぎプロンプト、Git bundleの取り込み方、PowerShellでのビルド・検証手順と期待値を記録した。
