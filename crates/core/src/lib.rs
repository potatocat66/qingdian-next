//! 轻点 Next 跨平台核心。
//!
//! 只包含与平台无关的逻辑：动作模型、脚本引擎、宏与配置。
//! 具体输入注入/截图/热键由 `qingdian-platform` 的 trait 实现提供。

pub mod expression;
pub mod functions;
pub mod image;
pub mod interpreter;
pub mod model;
pub mod parser;
pub mod script;
pub mod settings;
pub mod store;

pub use interpreter::*;
pub use model::*;
pub use parser::{export, parse, parse_key_combo, split_args};
pub use script::*;
pub use settings::LegacySettings;
pub use store::{load_dir, load_file, save_file, suggest_path};

/// 核心版本，便于兼容性诊断。
pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");


