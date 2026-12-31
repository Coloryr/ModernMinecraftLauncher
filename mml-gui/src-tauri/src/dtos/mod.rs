//! 传输对象 DTO —— 前端 IPC wire 形态，使用 TS 命名 camelCase。
//!
//! 配置 / 持久化文件如 gui_config.json、main_data.json 等用 Rust 命名，
//! 仅当跨 Tauri IPC 传输到前端时才转成 DTO，或 DTO 本身即 wire 形态，
//! 如事件负载 / 命令入参。纯传输、无业务方法的窗口类型也集中在此。

pub mod account_dto;
pub mod add_dto;
pub mod add_modpack_dto;
pub mod add_resource_dto;
pub mod analysis_dto;
pub mod args_dto;
pub mod build_info_dto;
pub mod collect_dto;
pub mod colormc_dto;
pub mod config_dto;
pub mod custom_home_dto;
pub mod custom_ui_dto;
pub mod download_dto;
pub mod export_dto;
pub mod gamepad_dto;
pub mod google_dto;
pub mod gui_config_dto;
pub mod instance_dto;
pub mod integration_dto;
pub mod java_download_dto;
pub mod java_dto;
pub mod log_dto;
pub mod main_dto;
pub mod mcp_dto;
pub mod minecraft_dto;
pub mod mod_export_dto;
pub mod motd_dto;
pub mod onedrive_dto;
pub mod openlist_dto;
pub mod resource_dto;
pub mod server_instance_dto;
pub mod settings_dto;
pub mod skin_dto;
pub mod stats_dto;
pub mod theme_dto;
pub mod upgrade_dto;
pub mod version_dto;
pub mod window_dto;

pub use account_dto::{AccountStoreDto, AccountStoreViewDto};
pub use add_dto::{
    ArchiveProbeDto, DetectedPackDto, DirEntry, FolderInstanceDto, LoaderProgressDto,
    NameConflictAnswer, NameConflictDto, PackProgressDto, ServerPackProbeDto,
};
pub use add_modpack_dto::{ModPackStatusDto, ModPackTaskDto};
pub use add_resource_dto::{
    DecPicDto, FileListDto, FileListItemDto, McmodDto, PicDto, ProjectDetailDto, ProjectDto,
    ProjectItemDto, ResourceSaveDto, ResourceStatusDto, ResourceTaskDto, SourceTypeDto, TagDto,
};
pub use analysis_dto::{CrashAnalysisDto, CrashFindingDto};
pub use args_dto::{EnvVarLineDto, InstanceArgsDto};
pub use build_info_dto::{BuildChannel, BuildInfoDto, ExeInfoDto};
pub use collect_dto::{CollectDataDto, CollectItemDto};
pub use colormc_dto::{ColorMcCompatDto, ColorMcInfoDto, ColorMcProgressDto, ColorMcReportDto};
pub use config_dto::{
    BytesSliceDto, ChunkFindDto, ConfigHunkDto, ConfigNbtDto, ConfigTextDto, FileItemDto,
    FileItemType, McaChunkDto, NbtEditDto, NbtKindDto, NbtNodeDto, NbtOpDto,
};
pub use custom_home_dto::{
    CustomHomeInfoDto, CustomHomeUpdateCheckDto, CustomHomeUpdateDto, CustomHomeUpdateProgressDto,
};
pub use custom_ui_dto::{CustomUiCssDto, CustomUiInfoDto, CustomUiPageDto};
pub use download_dto::{
    DownloadItemEvent, DownloadStatusDto, DownloadTaskDto, DownloadTaskEvent, DownloadThreadDto,
};
pub use export_dto::{ExportConfigDto, ExportEntryDto, ExportInfoDto, ExportProgressDto};
pub use gamepad_dto::{
    GamepadAxisDto, GamepadAxisRuleDto, GamepadAxisValueDto, GamepadButtonDto,
    GamepadButtonModeDto, GamepadButtonRuleDto, GamepadButtonValueDto, GamepadConfigDto,
    GamepadDto, GamepadExtraDto,
    GamepadLayoutDto, GamepadMouseDto, GamepadProfileDto, GamepadStateDto, GamepadStickDto,
};
pub use gui_config_dto::{
    ClientConfigDto, CustomCssItemDto, CustomPageItemDto, ExperimentalConfigDto, GuiConfigDto,
    GuiThemeDto, LoginLockItemDto, MainWindowConfigDto,
};
pub use instance_dto::{GroupDto, InstanceInfoDto};
pub use java_download_dto::{
    JavaArchiveExtractDto, JavaDownloadItemDto, JavaDownloadOptionsDto, JavaInstallStageDto,
    JavaInstallTaskDto, JavaTypes,
};
pub use java_dto::{JavaImportProgressDto, JavaInfoDto};
pub use log_dto::{LogFocusDto, LogSettingDto};
pub use mcp_dto::McpStatusDto;
pub use main_dto::{
    AutoSaveTargetDto, Block2dFaceDto, BlockGroupDto, BlockGroupsDto, BlockItemDto, BlockStatusDto,
    CustomJsonItemDto, ErrorEvent, ExitEvent, IconSourceDto, InstanceChangeEvent, InstanceLangDto,
    DebugLaunchDto, DebuggerInfoDto, InstancePatch, LaunchCommandDto, LaunchPrecheckDto, LogEvent,
    NewsItem, NsightInstallDto, ServerPackSourceTestDto, ServerPackSourcesDto, StartArgDto,
    StateEvent, SystemMemoryDto,
};
pub use minecraft_dto::{
    CompatMigrateDto, MinecraftImportDto, MinecraftInfoDto, MinecraftProgressDto,
    MinecraftVersionDto,
};
pub use update_dto::{UpdateAssetDto, UpdateInfoDto, UpdateTaskDto};
pub use openlist_dto::{
    FileSourceProgressDto, OpenListDownloadDto, OpenListListDto, OpenListNodeDto,
    OpenListRecordDto, OpenListServerDto,
};
pub use motd_dto::{MotdDto, MotdSegmentDto};
pub use resource_dto::{
    DataPackItemDto, DepProblemDto, DepProblemKindDto, ModAsmTargetDto, ModAutoMarkDto,
    ModAutoMarkProgressDto, ModDepEdgeDto, ModDepNodeDto, ModDepTreeDto, ModDuplicateDto,
    ModDuplicateFileDto, ModGroupDto, ModItemDto, ModMixinTargetDto, ModPackUpdateDto, ModPackUpdateTargetDto,
    ModImportCandidateDto, ModRenameDto, ModScanProgressDto, ModUpdateApplyDto, ModUpdateCheckDto, ModUpdateDoneDto,
    ModUpdateDto, ModUpdateProgressDto, ModUpdateProjectDto, ModUpdateRecordDto, PackItemDto,
    ResourceDropDto, ResourceViewDto, SaveBackupDto, SaveEditDto, SaveItemDto, SchematicBlockDto,
    SchematicDetailDto, SchematicItemDto, ScreenshotItemDto, ServerItemDto, ServerPackModDto,
    ShaderItemDto,
};
pub use server_instance_dto::{
    ServerInstanceChangesDto, ServerInstanceConfigDto, ServerInstanceIdDto,
    ServerInstanceMetaDto, ServerInstanceSnapshotDto,
    ServerInstanceSnapshotEntryDto,
    ServerInstanceOptionsDto, ServerInstancePickDto, ServerInstanceProgressDto,
    ServerInstanceResultDto,
};
pub use settings_dto::{
    BgInfoDto, DnsSettingDto, GameCheckSettingDto, LaunchSettingDto, LinkResourceDto,
    LinkResourcePageDto, LinkResourceQueryDto, LinkResourceTidyProgressDto,
    LinkResourceTidyResultDto, LocalFileChildDto, LocalFileEntryDto, NetworkSettingDto,
    ResourceMapProgressDto,
    ResourceMapResultDto, RunArgSettingDto, SettingsDefaultsDto, WindowSettingDto,
};
pub use stats_dto::{StatsDataDto, StatsInstanceDto, StatsPlayDayDto, StatsPlaytimeDto};
pub use theme_dto::ThemeKindDto;
pub use upgrade_dto::UpgradeStatusDto;
pub use version_dto::VersionInfoDto;
pub use window_dto::{DropPathDto, FileDropDto, MenuActionEvent, WindowSizeDto};

mod update_dto;
mod lobby_dto;
pub use lobby_dto::{
    LobbyBackgroundDto, LobbyCustomFrpDto, LobbyFrpAccountDto, LobbyFrpCreateDto, LobbyFrpDto,
    LobbyFrpKeysDto, LobbyFrpNodeDto, LobbyLocalGameDto, LobbyProfileDto, LobbyStateDto,
    LobbyTunnelDto, LobbyViewDto,
};
