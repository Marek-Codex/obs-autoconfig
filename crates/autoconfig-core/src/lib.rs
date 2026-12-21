pub mod backup;
pub mod hardware;
pub mod network;
pub mod optimizer;
pub mod platforms;
pub mod svg;

pub use backup::{backup_status, load_backup, save_backup, BackupStatus, ProfileBackup};
pub use hardware::{
    classify_primary_gpu, GpuAdapterInfo, GpuTier, GpuVendor, InstalledEncoderInfo, SystemSnapshot,
};
pub use network::{
    analyze_upload_samples, per_stream_upload_kbps, UploadAnalysis, UploadSampleInput,
};
pub use optimizer::{
    recommend, BenchmarkResults, ContentStyle, CurrentProfileSnapshot, DiffRow, EncoderBenchSample,
    FineTuneOverrides, OptimizeTarget, PlannedAudio, PlannedConfig, PlannedVideo, RecommendRequest,
    Recommendation, RecordingMode, UserIntent,
};
pub use platforms::{
    detect_platform, twitch_safe_uncapped_video_kbps, PlatformConstraints, ServiceSnapshot,
};
pub use svg::{compile_svg_path, ui_icon, PathOp, SvgError};
