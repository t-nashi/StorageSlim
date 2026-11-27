# Windowsでの画像・動画CLI検証

## Windows側のエージェントへ渡すプロンプト

> StorageSlimのWindows版CLIをPowerShellから実機検証してください。対象は `feature/psd-input` のJPEG修正 `e3342c2` とCLI追加 `980f487` です。最初に `AGENTS.md` を読み、現在の作業ツリーを保全してください。検証にはリポジトリ同梱サンプルと合成動画を使ってください。以下の手順を実行し、WindowsとRust、FFmpegのバージョン、検証したコミット、成功・失敗・未検証項目を報告し、結果を `docs/ai-context.md` に記録してください。

## コミットの取得

Macから受け取ったGit bundleをWindowsのダウンロードフォルダに置き、既存のStorageSlimリポジトリで次を実行する。bundleの前提コミットは `a9db4b3`。不足時は先に `git fetch origin` で既存履歴を取得する。各コマンドの成功を確認してから次へ進む。

```powershell
$bundle = Join-Path ([Environment]::GetFolderPath('UserProfile')) 'Downloads/StorageSlim-windows-cli.bundle'
git bundle verify $bundle
git fetch $bundle refs/heads/feature/psd-input
git worktree add --detach ../StorageSlim-windows-check FETCH_HEAD
Set-Location ../StorageSlim-windows-check
git rev-parse --short HEAD
git merge-base --is-ancestor 980f487 HEAD
```

## CLIのビルドと検証

RustのMSVCツールチェーンとVisual Studio C++ Build Toolsを使う。下のコマンドはリポジトリルートから実行する。各ネイティブコマンドの終了直後に `$LASTEXITCODE` を確認する。

```powershell
cargo test --locked --manifest-path src-tauri/cli/Cargo.toml
cargo build --release --locked --manifest-path src-tauri/cli/Cargo.toml
$cli = (Resolve-Path 'src-tauri/target/release/storageslim-cli.exe').Path
$work = Join-Path ([IO.Path]::GetTempPath()) ('StorageSlim 検証 ' + [guid]::NewGuid())
New-Item -ItemType Directory -Path $work | Out-Null
$jpg = 'samples/size-increase/lowquality-640x480.jpg'
$out = Join-Path $work '画像'
& $cli image --output $out --metadata strip --jpeg-quality 80 $jpg
(Get-FileHash $jpg).Hash -eq (Get-FileHash (Join-Path $out 'lowquality-640x480.jpg')).Hash
```

期待値は終了コード0、JSONの `savedSize` が0、SHA-256の比較が `True`。同じコマンドを再実行して連番出力も確認する。存在しない入力を追加した場合は成功分を保存して終了コード1、不正な引数は2になることを確認する。

動画ではWindows用の `ffmpeg.exe` と `ffprobe.exe` をPATHに置く。ツールの配置先を明示する場合はCLIの `--ffmpeg` に両者の格納フォルダを渡す。

```powershell
$clip = Join-Path $work '合成.mp4'
ffmpeg -v error -f lavfi -i testsrc2=size=640x360:rate=30 -t 4 -an -c:v mpeg4 $clip
foreach ($format in 'mp4','webm') {
    $dest = Join-Path $work $format
    & $cli video --output $dest --format $format --long-edge 320 $clip
    if ($LASTEXITCODE -ne 0) { Write-Warning "$format の変換失敗"; continue }
    ffprobe -v error -select_streams v:0 -show_entries stream=codec_name,width,height -of csv=p=0 (Join-Path $dest "合成.$format")
}
```

MP4は `h264,320,180`、WebMは `vp9,320,180` を確認する。エンコーダ不足で失敗した場合はFFmpegの構成とエラーを記録する。さらに長い合成動画を用意し、動画エンコード中のCtrl+Cで終了コード130、未完成の出力・一時ファイルが残らないことを確認する。上書き検証には一時フォルダ内のサンプル複製を使う。
