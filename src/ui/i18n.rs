use crate::state::Locale;

#[derive(Clone, Copy, Debug)]
pub enum TextKey {
    ScanFolder,
    NewTerminal,
    Projects,
    Pinned,
    AllProjects,
    SearchPlaceholder,
    SearchFiles,
    ResetLayout,
    NoProjects,
    Missing,
    Relocate,
    Remove,
    FilePreview,
    SelectFileHint,
    BinaryNotice,
    TooLargeNotice,
    AutoReload,
    OpenExternal,
    OpenFile,
    CopyScreen,
    Exited,
    FallbackNotice,
    Edit,
    Save,
    Preview,
    Glass,
    Opacity,
    Gloss,
    RenameTab,
    MoreActions,
    CloseTab,
    NewFile,
    NewFolder,
    Rename,
    Delete,
    Cancel,
    StatusRunning,
    StatusDone,
    PinTab,
    UnpinTab,
    RevealInFileManager,
    LightAnimations,
    GlowAnimOff,
    GlowAnimEco,
    GlowAnimFull,
    ExpandTerminalLeft,
    CollapseTerminalRight,
    WordWrap,
    DisplaySettings,
    Paste,
}

pub fn tr(locale: Locale, key: TextKey) -> &'static str {
    match (locale, key) {
        (Locale::En, TextKey::ScanFolder) => "Add / Scan Folder",
        (Locale::Th, TextKey::ScanFolder) => "เพิ่ม / สแกนโฟลเดอร์",
        (Locale::En, TextKey::NewTerminal) => "New AI Terminal",
        (Locale::Th, TextKey::NewTerminal) => "เปิด AI Terminal ใหม่",
        (Locale::En, TextKey::Projects) => "Projects",
        (Locale::Th, TextKey::Projects) => "โปรเจกต์",
        (Locale::En, TextKey::Pinned) => "PINNED",
        (Locale::Th, TextKey::Pinned) => "ปักหมุด",
        (Locale::En, TextKey::AllProjects) => "ALL PROJECTS",
        (Locale::Th, TextKey::AllProjects) => "โปรเจกต์ทั้งหมด",
        (Locale::En, TextKey::SearchPlaceholder) => "Search projects...",
        (Locale::Th, TextKey::SearchPlaceholder) => "ค้นหาโปรเจกต์...",
        (Locale::En, TextKey::SearchFiles) => "Search files...",
        (Locale::Th, TextKey::SearchFiles) => "ค้นหาไฟล์...",
        (Locale::En, TextKey::ResetLayout) => "Reset window position & layout",
        (Locale::Th, TextKey::ResetLayout) => "รีเซ็ตตำแหน่งหน้าต่างและ layout",
        (Locale::En, TextKey::NoProjects) => "No projects yet. Click Add / Scan Folder.",
        (Locale::Th, TextKey::NoProjects) => "ยังไม่มีโปรเจกต์ กด เพิ่ม / สแกนโฟลเดอร์",
        (Locale::En, TextKey::Missing) => "missing",
        (Locale::Th, TextKey::Missing) => "ไม่พบโฟลเดอร์",
        (Locale::En, TextKey::Relocate) => "Relocate",
        (Locale::Th, TextKey::Relocate) => "ย้ายตำแหน่ง",
        (Locale::En, TextKey::Remove) => "Remove",
        (Locale::Th, TextKey::Remove) => "ลบออก",
        (Locale::En, TextKey::FilePreview) => "File Preview",
        (Locale::Th, TextKey::FilePreview) => "พรีวิวไฟล์",
        (Locale::En, TextKey::SelectFileHint) => "Select a file from Explorer to preview.",
        (Locale::Th, TextKey::SelectFileHint) => "คลิกเลือกไฟล์จาก Explorer เพื่อดูพรีวิว",
        (Locale::En, TextKey::BinaryNotice) => "Binary file preview is disabled.",
        (Locale::Th, TextKey::BinaryNotice) => "ไม่สามารถแสดงพรีวิวไฟล์ Binary ได้",
        (Locale::En, TextKey::TooLargeNotice) => "File exceeds 1 MB preview limit.",
        (Locale::Th, TextKey::TooLargeNotice) => "ไฟล์มีขนาดเกิน 1 MB สำหรับพรีวิว",
        (Locale::En, TextKey::AutoReload) => "auto-reload",
        (Locale::Th, TextKey::AutoReload) => "รีโหลดอัตโนมัติ",
        (Locale::En, TextKey::OpenExternal) => "External",
        (Locale::Th, TextKey::OpenExternal) => "เปิดข้างนอก",
        (Locale::En, TextKey::OpenFile) => "Open",
        (Locale::Th, TextKey::OpenFile) => "เปิดไฟล์",
        (Locale::En, TextKey::CopyScreen) => "Copy",
        (Locale::Th, TextKey::CopyScreen) => "คัดลอก",
        (Locale::En, TextKey::Exited) => "exited",
        (Locale::Th, TextKey::Exited) => "ปิดแล้ว",
        (Locale::En, TextKey::FallbackNotice) => "CLI not found; opened shell",
        (Locale::Th, TextKey::FallbackNotice) => "ไม่พบ CLI เปิด Shell แทน",
        (Locale::En, TextKey::Edit) => "Edit",
        (Locale::Th, TextKey::Edit) => "แก้ไข",
        (Locale::En, TextKey::Save) => "Save",
        (Locale::Th, TextKey::Save) => "บันทึก",
        (Locale::En, TextKey::Preview) => "Preview",
        (Locale::Th, TextKey::Preview) => "พรีวิว",
        (Locale::En, TextKey::Glass) => "Glass",
        (Locale::Th, TextKey::Glass) => "แก้วใส",
        (Locale::En, TextKey::Opacity) => "Opacity",
        (Locale::Th, TextKey::Opacity) => "ความทึบ",
        (Locale::En, TextKey::Gloss) => "Gloss",
        (Locale::Th, TextKey::Gloss) => "ความมันวาว",
        (Locale::En, TextKey::RenameTab) => "Rename tab",
        (Locale::Th, TextKey::RenameTab) => "เปลี่ยนชื่อแท็บ",
        (Locale::En, TextKey::MoreActions) => "More actions",
        (Locale::Th, TextKey::MoreActions) => "คำสั่งเพิ่มเติม",
        (Locale::En, TextKey::CloseTab) => "Close tab",
        (Locale::Th, TextKey::CloseTab) => "ปิดแท็บ",
        (Locale::En, TextKey::NewFile) => "New File",
        (Locale::Th, TextKey::NewFile) => "สร้างไฟล์ใหม่",
        (Locale::En, TextKey::NewFolder) => "New Folder",
        (Locale::Th, TextKey::NewFolder) => "สร้างโฟลเดอร์ใหม่",
        (Locale::En, TextKey::Rename) => "Rename",
        (Locale::Th, TextKey::Rename) => "เปลี่ยนชื่อ",
        (Locale::En, TextKey::Delete) => "Delete",
        (Locale::Th, TextKey::Delete) => "ลบ",
        (Locale::En, TextKey::Cancel) => "Cancel",
        (Locale::Th, TextKey::Cancel) => "ยกเลิก",
        (Locale::En, TextKey::StatusRunning) => "Running",
        (Locale::Th, TextKey::StatusRunning) => "กำลังรัน",
        (Locale::En, TextKey::StatusDone) => "Done",
        (Locale::Th, TextKey::StatusDone) => "จบแล้ว",
        (Locale::En, TextKey::PinTab) => "Pin file tab",
        (Locale::Th, TextKey::PinTab) => "ปักหมุดแท็บไฟล์",
        (Locale::En, TextKey::UnpinTab) => "Unpin file tab",
        (Locale::Th, TextKey::UnpinTab) => "เลิกปักหมุดแท็บไฟล์",
        (Locale::En, TextKey::RevealInFileManager) => {
            if cfg!(target_os = "macos") {
                "Reveal in Finder"
            } else if cfg!(windows) {
                "Reveal in Explorer"
            } else {
                "Show in Folder"
            }
        }
        (Locale::Th, TextKey::RevealInFileManager) => {
            if cfg!(target_os = "macos") {
                "เปิดใน Finder"
            } else if cfg!(windows) {
                "เปิดใน Explorer"
            } else {
                "เปิดโฟลเดอร์"
            }
        }
        (Locale::En, TextKey::LightAnimations) => "Glow animations",
        (Locale::Th, TextKey::LightAnimations) => "แอนิเมชันแสง",
        (Locale::En, TextKey::GlowAnimOff) => "Off",
        (Locale::Th, TextKey::GlowAnimOff) => "ปิด",
        (Locale::En, TextKey::GlowAnimEco) => "Eco",
        (Locale::Th, TextKey::GlowAnimEco) => "ประหยัด",
        (Locale::En, TextKey::GlowAnimFull) => "Orbit",
        (Locale::Th, TextKey::GlowAnimFull) => "วิ่งรอบ",
        (Locale::En, TextKey::ExpandTerminalLeft) => "Expand terminal left",
        (Locale::Th, TextKey::ExpandTerminalLeft) => "ขยาย Terminal ไปทางซ้าย",
        (Locale::En, TextKey::CollapseTerminalRight) => "Restore split view",
        (Locale::Th, TextKey::CollapseTerminalRight) => "กลับเป็น 2 ฝั่ง",
        (Locale::En, TextKey::WordWrap) => "Word wrap",
        (Locale::Th, TextKey::WordWrap) => "ตัดคำอัตโนมัติ",
        (Locale::En, TextKey::DisplaySettings) => "Display Settings",
        (Locale::Th, TextKey::DisplaySettings) => "ตั้งค่าการแสดงผล",
        (Locale::En, TextKey::Paste) => "Paste",
        (Locale::Th, TextKey::Paste) => "วาง",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_locales_return_non_empty_labels() {
        for locale in [Locale::En, Locale::Th] {
            for key in [
                TextKey::ScanFolder,
                TextKey::NewTerminal,
                TextKey::Projects,
                TextKey::Pinned,
                TextKey::AllProjects,
                TextKey::FilePreview,
                TextKey::OpenExternal,
                TextKey::RevealInFileManager,
                TextKey::LightAnimations,
                TextKey::GlowAnimOff,
                TextKey::GlowAnimEco,
                TextKey::GlowAnimFull,
                TextKey::ExpandTerminalLeft,
                TextKey::WordWrap,
                TextKey::DisplaySettings,
                TextKey::Paste,
            ] {
                assert!(!tr(locale, key).trim().is_empty());
            }
        }
    }
}
