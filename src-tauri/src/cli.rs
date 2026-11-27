use std::{
    io::{self, Write},
    process::ExitCode,
    str::FromStr,
    sync::atomic::Ordering,
};

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
use serde::Serialize;

use crate::{
    inspect_inputs_impl, process_batch_impl,
    video::{
        self, AudioMode, QualityPreset, VideoOutputFormat, VideoProcessRequest, VideoSettings,
    },
    BatchControl, BatchSettings, MetadataMode, OutputFormat, OutputMode, ProcessRequest,
    QualitySettings, ResizeMode, ResizeSettings, ResizeUnit, SkippedItem, TimestampSettings,
    DECODE_LIMIT_DEFAULT_MB,
};

#[derive(Parser)]
#[command(
    name = "storageslim-cli",
    version,
    about = "画像と動画をローカルで圧縮・変換します"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// 画像を圧縮・変換
    Image(ImageArgs),
    /// FFmpegで動画を圧縮・変換
    Video(VideoArgs),
}

#[derive(Args)]
struct CommonArgs {
    /// 出力先のフォルダ
    #[arg(short, long, value_name = "DIR", value_parser = parse_output_dir)]
    output: String,
    /// 出力先に同名ファイルがあれば上書き
    #[arg(long)]
    overwrite: bool,
    /// 入力の作成日時を引き継ぐ（Windows）
    #[arg(long)]
    preserve_creation_time: bool,
    /// 入力の更新日時を引き継ぐ
    #[arg(long)]
    preserve_last_write_time: bool,
    /// 標準エラーへの進捗出力を省略
    #[arg(short, long)]
    quiet: bool,
    /// 入力ファイルまたはフォルダ（フォルダは再帰探索）
    #[arg(required = true, value_name = "INPUT")]
    inputs: Vec<String>,
    #[command(flatten)]
    resize: ResizeArgs,
}

impl CommonArgs {
    fn timestamps(&self) -> TimestampSettings {
        TimestampSettings {
            preserve_creation_time: self.preserve_creation_time,
            preserve_last_write_time: self.preserve_last_write_time,
        }
    }
}

fn parse_output_dir(path: &str) -> std::result::Result<String, &'static str> {
    if path.trim().is_empty() {
        return Err("出力先のフォルダを指定してください");
    }
    Ok(path.to_owned())
}

#[derive(Args)]
#[group(multiple = false)]
struct ResizeArgs {
    /// 幅を指定（例 1200 または 75%）
    #[arg(long)]
    width: Option<ResizeValue>,
    /// 高さを指定（pxまたは%）
    #[arg(long)]
    height: Option<ResizeValue>,
    /// 長辺を指定（pxまたは%）
    #[arg(long)]
    long_edge: Option<ResizeValue>,
}

impl ResizeArgs {
    fn settings(self) -> ResizeSettings {
        for (mode, arg) in [
            (ResizeMode::Width, self.width),
            (ResizeMode::Height, self.height),
            (ResizeMode::LongEdge, self.long_edge),
        ] {
            if let Some(ResizeValue(value, unit)) = arg {
                return ResizeSettings {
                    mode,
                    value: Some(value),
                    unit,
                };
            }
        }
        ResizeSettings {
            mode: ResizeMode::None,
            value: None,
            unit: ResizeUnit::Px,
        }
    }
}

#[derive(Clone)]
struct ResizeValue(u32, ResizeUnit);

impl FromStr for ResizeValue {
    type Err = &'static str;

    fn from_str(raw: &str) -> std::result::Result<Self, Self::Err> {
        let (digits, unit) = match raw.strip_suffix('%') {
            Some(digits) => (digits, ResizeUnit::Percent),
            None => (raw, ResizeUnit::Px),
        };
        match digits.parse::<u32>() {
            Ok(value) if value > 0 && (!matches!(unit, ResizeUnit::Percent) || value <= 100) => {
                Ok(Self(value, unit))
            }
            _ => Err("正のピクセル数または1〜100%を指定してください"),
        }
    }
}

#[derive(Args)]
struct ImageArgs {
    #[command(flatten)]
    common: CommonArgs,
    #[arg(short, long, value_enum, default_value = "original")]
    format: OutputFormat,
    #[arg(long, value_enum, default_value = "strip")]
    metadata: MetadataMode,
    /// JPEGの品質
    #[arg(long, default_value_t = 82, value_parser = clap::value_parser!(u8).range(1..=100))]
    jpeg_quality: u8,
    /// WebPの品質
    #[arg(long, default_value_t = 80, value_parser = clap::value_parser!(u8).range(1..=100))]
    webp_quality: u8,
    /// AVIFの品質
    #[arg(long, default_value_t = 55, value_parser = clap::value_parser!(u8).range(1..=100))]
    avif_quality: u8,
    /// PNGの圧縮レベル
    #[arg(long, default_value_t = 6, value_parser = clap::value_parser!(u8).range(0..=9))]
    png_compression: u8,
    /// GIFの色数
    #[arg(long, default_value_t = 128, value_parser = clap::value_parser!(u16).range(2..=256))]
    gif_colors: u16,
    /// デコード時のメモリ上限（MB）
    #[arg(long, default_value_t = DECODE_LIMIT_DEFAULT_MB, value_parser = clap::value_parser!(u32).range(64..=8192))]
    decode_limit_mb: u32,
}

#[derive(Clone, ValueEnum)]
enum VideoMetadata {
    Strip,
    Keep,
}

#[derive(Args)]
struct VideoArgs {
    #[command(flatten)]
    common: CommonArgs,
    #[arg(short, long, value_enum, default_value = "mp4")]
    format: VideoOutputFormat,
    #[arg(long, value_enum, default_value = "strip")]
    metadata: VideoMetadata,
    #[arg(long, value_enum, default_value = "standard")]
    quality: QualityPreset,
    /// CRF（対応するエンコーダのみ）
    #[arg(long, value_parser = clap::value_parser!(u32).range(0..=63))]
    crf: Option<u32>,
    /// 最大フレームレート
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
    fps_limit: Option<u32>,
    #[arg(long, value_enum, default_value = "copy")]
    audio: AudioMode,
    /// 音声を再エンコードする場合のビットレート（kbps）
    #[arg(long, default_value_t = 128, value_parser = clap::value_parser!(u32).range(1..))]
    audio_bitrate_kbps: u32,
    /// ffmpeg実行ファイル、またはffmpegとffprobeを置いたフォルダ
    #[arg(long, value_name = "PATH")]
    ffmpeg: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Report<T> {
    results: Vec<T>,
    skipped: Vec<SkippedItem>,
    excluded_count: usize,
    interrupted: bool,
}

fn print_progress(event: impl Serialize) {
    // 進捗の出力先が閉じられても処理は続行する。
    let mut stderr = io::stderr().lock();
    if serde_json::to_writer(&mut stderr, &event).is_ok() {
        let _ = stderr.write_all(b"\n");
    }
}

fn emit_report<T: Serialize>(report: Report<T>, all_succeeded: bool) -> Result<ExitCode> {
    let mut stdout = io::stdout().lock();
    serde_json::to_writer(&mut stdout, &report)?;
    stdout.write_all(b"\n")?;
    stdout.flush()?;
    Ok(if report.interrupted {
        ExitCode::from(130)
    } else if all_succeeded && !report.results.is_empty() && report.skipped.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn run_image(args: ImageArgs, control: BatchControl) -> Result<ExitCode> {
    let timestamps = args.common.timestamps();
    let inspected = inspect_inputs_impl(args.common.inputs)?;
    let settings = BatchSettings {
        output_format: args.format,
        output_mode: OutputMode::Custom,
        custom_output_dir: Some(args.common.output),
        overwrite: args.common.overwrite,
        resize: args.common.resize.settings(),
        quality: QualitySettings {
            jpeg_quality: args.jpeg_quality,
            webp_quality: f32::from(args.webp_quality),
            avif_quality: args.avif_quality,
            png_compression: args.png_compression,
            gif_colors: args.gif_colors,
        },
        metadata_mode: args.metadata,
        timestamps,
        decode_limit_mb: args.decode_limit_mb,
    };
    let results = if control.stop_requested.load(Ordering::SeqCst) || inspected.entries.is_empty() {
        Vec::new()
    } else {
        let request = ProcessRequest {
            entries: inspected.entries,
            settings,
        };
        process_batch_impl(request, control.clone(), &|event| {
            if !args.common.quiet {
                print_progress(event);
            }
        })?
        .results
    };
    let all_succeeded = results.iter().all(|result| result.success);
    emit_report(
        Report {
            results,
            skipped: inspected.skipped,
            excluded_count: 0,
            interrupted: control.stop_requested.load(Ordering::SeqCst),
        },
        all_succeeded,
    )
}

fn run_video(args: VideoArgs, control: BatchControl) -> Result<ExitCode> {
    let timestamps = args.common.timestamps();
    let inspected = video::inspect_impl(args.common.inputs, args.ffmpeg.as_deref())?;
    let settings = VideoSettings {
        output_format: args.format,
        output_mode: OutputMode::Custom,
        custom_output_dir: Some(args.common.output),
        overwrite: args.common.overwrite,
        resize: args.common.resize.settings(),
        quality_preset: args.quality,
        crf_override: args.crf,
        fps_limit: args.fps_limit,
        audio_mode: args.audio,
        audio_bitrate_kbps: args.audio_bitrate_kbps,
        metadata_mode: match args.metadata {
            VideoMetadata::Strip => MetadataMode::Strip,
            VideoMetadata::Keep => MetadataMode::Keep,
        },
        timestamps,
        ffmpeg_path: args.ffmpeg,
    };
    let results = if control.stop_requested.load(Ordering::SeqCst) || inspected.entries.is_empty() {
        Vec::new()
    } else {
        let request = VideoProcessRequest {
            entries: inspected.entries,
            settings,
        };
        video::process_impl(request, control.clone(), &|event| {
            if !args.common.quiet {
                print_progress(event);
            }
        })?
        .results
    };
    let all_succeeded = results.iter().all(|result| result.success);
    emit_report(
        Report {
            results,
            skipped: inspected.skipped,
            excluded_count: inspected.excluded_count,
            interrupted: control.stop_requested.load(Ordering::SeqCst),
        },
        all_succeeded,
    )
}

pub fn run() -> ExitCode {
    let cli = Cli::parse();
    let control = BatchControl::default();
    let stop_requested = control.stop_requested.clone();
    let result = ctrlc::set_handler(move || stop_requested.store(true, Ordering::SeqCst))
        .context("Ctrl+Cの処理を登録できませんでした")
        .and_then(|_| match cli.command {
            Command::Image(args) => run_image(args, control),
            Command::Video(args) => run_video(args, control),
        });
    match result {
        Ok(code) => code,
        Err(error) => {
            eprintln!("{error:#}");
            ExitCode::FAILURE
        }
    }
}
