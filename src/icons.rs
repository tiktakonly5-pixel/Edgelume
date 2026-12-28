use crate::gfx::v2;
use windows::{
    core::*,
    Win32::Graphics::Direct2D::{Common::*, *},
};

// 24x24 icons. "#" at the start means filled, "%" filled with holes, the rest are lines.
pub const LOGO: &str = "#M1 5 C1 2.8 2.8 1 5 1 L10 1 C10.55 1 11 1.45 11 2 L11 10 C11 10.55 10.55 11 10 11 L2 11 C1.45 11 1 10.55 1 10 Z M23 5 C23 2.8 21.2 1 19 1 L14 1 C13.45 1 13 1.45 13 2 L13 10 C13 10.55 13.45 11 14 11 L22 11 C22.55 11 23 10.55 23 10 Z M1 19 C1 21.2 2.8 23 5 23 L10 23 C10.55 23 11 22.55 11 22 L11 14 C11 13.45 10.55 13 10 13 L2 13 C1.45 13 1 13.45 1 14 Z M23 19 C23 21.2 21.2 23 19 23 L14 23 C13.45 23 13 22.55 13 22 L13 14 C13 13.45 13.45 13 14 13 L22 13 C22.55 13 23 13.45 23 14 Z";
pub const CALENDAR: &str = "M6 5 L18 5 A2 2 0 0 1 20 7 L20 18 A2 2 0 0 1 18 20 L6 20 A2 2 0 0 1 4 18 L4 7 A2 2 0 0 1 6 5 Z M4 10 L20 10 M8.5 3 L8.5 6.5 M15.5 3 L15.5 6.5";
pub const HABIT: &str = "M4 12 A8 8 0 0 1 17.9 6.6 L20 8.8 M20 4.4 L20 8.8 L15.6 8.8 M20 12 A8 8 0 0 1 6.1 17.4 L4 15.2 M4 19.6 L4 15.2 L8.4 15.2";
pub const STAR: &str = "M12 3.6 L14.6 8.9 L20.4 9.7 L16.2 13.8 L17.2 19.6 L12 16.9 L6.8 19.6 L7.8 13.8 L3.6 9.7 L9.4 8.9 Z";
pub const STAR_F: &str = "#M12 3.6 L14.6 8.9 L20.4 9.7 L16.2 13.8 L17.2 19.6 L12 16.9 L6.8 19.6 L7.8 13.8 L3.6 9.7 L9.4 8.9 Z";
pub const PULSE: &str = "M2.5 12 L7 12 L9.5 5 L14.5 19 L17 12 L21.5 12";
pub const TOOLS: &str = "M5 9 L19 9 A2 2 0 0 1 21 11 L21 18 A2 2 0 0 1 19 20 L5 20 A2 2 0 0 1 3 18 L3 11 A2 2 0 0 1 5 9 Z M8.5 9 L8.5 6.5 A2 2 0 0 1 10.5 4.5 L13.5 4.5 A2 2 0 0 1 15.5 6.5 L15.5 9 M3 14 L9.6 14 M14.4 14 L21 14 M9.6 12.5 L14.4 12.5 L14.4 15.7 L9.6 15.7 Z";
pub const SCAN: &str = "M4 8.5 L4 6 A2 2 0 0 1 6 4 L8.5 4 M15.5 4 L18 4 A2 2 0 0 1 20 6 L20 8.5 M20 15.5 L20 18 A2 2 0 0 1 18 20 L15.5 20 M8.5 20 L6 20 A2 2 0 0 1 4 18 L4 15.5 M8.5 9 L15.5 9 M12 9 L12 15.5";
pub const DROPPER: &str = "M10.5 8 L16 13.5 M12 9.5 L4.6 16.9 L3.6 20.4 L7.1 19.4 L14.5 12 M13.4 7.6 L16.9 4.1 A2.1 2.1 0 0 1 19.9 7.1 L16.4 10.6";
pub const CROP: &str = "M6.5 2.5 L6.5 15.5 A2 2 0 0 0 8.5 17.5 L21.5 17.5 M2.5 6.5 L15.5 6.5 A2 2 0 0 1 17.5 8.5 L17.5 21.5";
pub const CLIP: &str = "M9 4.8 L7 4.8 A2 2 0 0 0 5 6.8 L5 19 A2 2 0 0 0 7 21 L17 21 A2 2 0 0 0 19 19 L19 6.8 A2 2 0 0 0 17 4.8 L15 4.8 M10 3 L14 3 A1 1 0 0 1 15 4 L15 5.6 A1 1 0 0 1 14 6.6 L10 6.6 A1 1 0 0 1 9 5.6 L9 4 A1 1 0 0 1 10 3 Z M9 11.5 L15 11.5 M9 15.5 L13 15.5";
pub const SHELF: &str = "M3.5 13 L8 13 L9.5 15.6 L14.5 15.6 L16 13 L20.5 13 M6.4 5.2 L3.5 13 L3.5 18 A2 2 0 0 0 5.5 20 L18.5 20 A2 2 0 0 0 20.5 18 L20.5 13 L17.6 5.2 A1.8 1.8 0 0 0 15.9 4 L8.1 4 A1.8 1.8 0 0 0 6.4 5.2 Z";
pub const NOTE: &str = "M3.8 7 L5.4 8.6 L8.6 5.2 M3.8 16.6 L5.4 18.2 L8.6 14.8 M12.4 7 L20.4 7 M12.4 16.6 L20.4 16.6";
pub const CUP: &str = "M5 9 L16 9 L16 15 A4 4 0 0 1 12 19 L9 19 A4 4 0 0 1 5 15 Z M16 10.5 L17.5 10.5 A2.5 2.5 0 0 1 17.5 15.5 L16 15.5 M8.5 3.4 L8.5 5.8 M12.5 3.4 L12.5 5.8";
pub const MIC: &str = "M12 3 A3 3 0 0 1 15 6 L15 11.5 A3 3 0 0 1 9 11.5 L9 6 A3 3 0 0 1 12 3 Z M5.5 11.5 A6.5 6.5 0 0 0 18.5 11.5 M12 18 L12 21";
pub const MIC_OFF: &str = "M9 9 L9 11.5 A3 3 0 0 0 14.1 13.6 M15 10.6 L15 6 A3 3 0 0 0 9.4 4.5 M5.5 11.5 A6.5 6.5 0 0 0 16.6 16.1 M18.5 11.5 A6.5 6.5 0 0 1 18 14 M12 18 L12 21 M3.5 3.5 L20.5 20.5";
pub const COPY: &str = "M10 8 L18 8 A2 2 0 0 1 20 10 L20 18 A2 2 0 0 1 18 20 L10 20 A2 2 0 0 1 8 18 L8 10 A2 2 0 0 1 10 8 Z M5.2 16 A1.4 1.4 0 0 1 4 14.6 L4 6 A2 2 0 0 1 6 4 L14.6 4 A1.4 1.4 0 0 1 16 5.2";
pub const BELL: &str = "M12 3.5 A5.8 5.8 0 0 1 17.8 9.3 C17.8 13.6 19.6 15.4 19.6 16.8 L4.4 16.8 C4.4 15.4 6.2 13.6 6.2 9.3 A5.8 5.8 0 0 1 12 3.5 Z M10 20.3 L14 20.3";
pub const SEARCH: &str = "M4 10.5 A6.5 6.5 0 1 0 17 10.5 A6.5 6.5 0 1 0 4 10.5 Z M15.4 15.4 L20.5 20.5";
pub const PLAY: &str = "#M7 4.6 C7 3.6 8 3.1 8.8 3.6 L19.6 10.8 C20.4 11.4 20.4 12.6 19.6 13.2 L8.8 20.4 C8 20.9 7 20.4 7 19.4 Z";
pub const PAUSE: &str = "#M6 5 A1 1 0 0 1 7 4 L9 4 A1 1 0 0 1 10 5 L10 19 A1 1 0 0 1 9 20 L7 20 A1 1 0 0 1 6 19 Z M14 5 A1 1 0 0 1 15 4 L17 4 A1 1 0 0 1 18 5 L18 19 A1 1 0 0 1 17 20 L15 20 A1 1 0 0 1 14 19 Z";
pub const SONG: &str = "M9 17.5 A2.8 2.8 0 1 1 3.4 17.5 A2.8 2.8 0 1 1 9 17.5 Z M9 17.5 L9 5.6 L19.6 3.6 L19.6 15.2 M19.6 15.2 A2.8 2.8 0 1 1 14 15.2 A2.8 2.8 0 1 1 19.6 15.2 Z";
pub const NEXT: &str = "#M4 5.6 C4 4.6 5 4.1 5.8 4.6 L15.2 11 C15.9 11.5 15.9 12.5 15.2 13 L5.8 19.4 C5 19.9 4 19.4 4 18.4 Z M17.4 5.2 A1.3 1.3 0 0 1 20 5.2 L20 18.8 A1.3 1.3 0 0 1 17.4 18.8 Z";
pub const PREV: &str = "#M20 5.6 C20 4.6 19 4.1 18.2 4.6 L8.8 11 C8.1 11.5 8.1 12.5 8.8 13 L18.2 19.4 C19 19.9 20 19.4 20 18.4 Z M6.6 5.2 A1.3 1.3 0 0 0 4 5.2 L4 18.8 A1.3 1.3 0 0 0 6.6 18.8 Z";
pub const WIFI: &str = "M2.5 9.2 A14 14 0 0 1 21.5 9.2 M5.8 12.8 A9 9 0 0 1 18.2 12.8 M9 16.2 A4.4 4.4 0 0 1 15 16.2 M12 19.6 L12 19.7";
pub const WIFI_OFF: &str = "M3 3 L21 21 M5.8 12.8 A9 9 0 0 1 10 10.4 M15.2 10.9 A9 9 0 0 1 18.2 12.8 M2.5 9.2 A14 14 0 0 1 7 6.4 M11.5 5.5 A14 14 0 0 1 21.5 9.2 M9 16.2 A4.4 4.4 0 0 1 15 16.2 M12 19.6 L12 19.7";
pub const LAN: &str = "M9 3 L15 3 L15 9 L9 9 Z M3 15 L9 15 L9 21 L3 21 Z M15 15 L21 15 L21 21 L15 21 Z M12 9 L12 12 M6 15 L6 12 L18 12 L18 15";
pub const BT: &str = "M7 7.5 L17 16.5 L12 21 L12 3 L17 7.5 L7 16.5";
pub const RIGHT: &str = "M9.5 5.5 L16 12 L9.5 18.5";
pub const LEFT: &str = "M14.5 5.5 L8 12 L14.5 18.5";
pub const UP: &str = "M5.5 14.5 L12 8 L18.5 14.5";
pub const DOWN: &str = "M5.5 9.5 L12 16 L18.5 9.5";
pub const SEND: &str = "M12 19 L12 5.5 M6 11.3 L12 5.3 L18 11.3";
pub const PANES: &str = "M4 5 A1 1 0 0 1 5 4 L10 4 L10 20 L5 20 A1 1 0 0 1 4 19 Z M14 4 L19 4 A1 1 0 0 1 20 5 L20 10 L14 10 Z M14 14 L20 14 L20 19 A1 1 0 0 1 19 20 L14 20 Z";
pub const LAPTOP: &str = "M5 6.5 A1.5 1.5 0 0 1 6.5 5 L17.5 5 A1.5 1.5 0 0 1 19 6.5 L19 15 L5 15 Z M2.5 18.5 L21.5 18.5";
pub const HEADPHONES: &str = "M4 15 L4 12 A8 8 0 0 1 20 12 L20 15 M4 14.5 L6.5 14.5 A1 1 0 0 1 7.5 15.5 L7.5 19 A1 1 0 0 1 6.5 20 L5.5 20 A1.5 1.5 0 0 1 4 18.5 Z M20 14.5 L17.5 14.5 A1 1 0 0 0 16.5 15.5 L16.5 19 A1 1 0 0 0 17.5 20 L18.5 20 A1.5 1.5 0 0 0 20 18.5 Z";
pub const MOUSE: &str = "M6 9 A6 6 0 0 1 18 9 L18 15 A6 6 0 0 1 6 15 Z M12 6.5 L12 10";
pub const KEYBOARD: &str = "M2.5 7.5 A1.5 1.5 0 0 1 4 6 L20 6 A1.5 1.5 0 0 1 21.5 7.5 L21.5 16.5 A1.5 1.5 0 0 1 20 18 L4 18 A1.5 1.5 0 0 1 2.5 16.5 Z M8 14.5 L16 14.5 M6.5 10 L6.6 10 M10.2 10 L10.3 10 M13.8 10 L13.9 10 M17.4 10 L17.5 10";
pub const GAMEPAD: &str = "M7.5 7 L16.5 7 A5 5 0 0 1 21.3 11 L22 15.5 A2.4 2.4 0 0 1 17.8 17.4 L15.8 15 L8.2 15 L6.2 17.4 A2.4 2.4 0 0 1 2 15.5 L2.7 11 A5 5 0 0 1 7.5 7 Z M8 9.5 L8 12.5 M6.5 11 L9.5 11 M15.5 10 L15.6 10 M17.4 12 L17.5 12";
pub const PHONE: &str = "M7 4.5 A1.5 1.5 0 0 1 8.5 3 L15.5 3 A1.5 1.5 0 0 1 17 4.5 L17 19.5 A1.5 1.5 0 0 1 15.5 21 L8.5 21 A1.5 1.5 0 0 1 7 19.5 Z M11 18 L13 18";
pub const CPU: &str = "M6.5 6.5 L17.5 6.5 L17.5 17.5 L6.5 17.5 Z M10 10 L14 10 L14 14 L10 14 Z M9.5 3 L9.5 6 M14.5 3 L14.5 6 M9.5 18 L9.5 21 M14.5 18 L14.5 21 M3 9.5 L6 9.5 M3 14.5 L6 14.5 M18 9.5 L21 9.5 M18 14.5 L21 14.5";
pub const DISK: &str = "M5.5 5 L18.5 5 L21.5 13 L21.5 18 A1 1 0 0 1 20.5 19 L3.5 19 A1 1 0 0 1 2.5 18 L2.5 13 Z M2.5 13 L21.5 13 M17.5 16 L17.6 16";
pub const GPU: &str = "M3 5 L3 19 M3 7 L20 7 A1 1 0 0 1 21 8 L21 15 A1 1 0 0 1 20 16 L3 16 M9 11.5 A2.6 2.6 0 1 0 14.2 11.5 A2.6 2.6 0 1 0 9 11.5 Z M7 16 L7 18.5 L13 18.5 L13 16 M18 10.5 L18 12.5";
pub const BATTERY: &str = "M3 8.5 A1.5 1.5 0 0 1 4.5 7 L17.5 7 A1.5 1.5 0 0 1 19 8.5 L19 15.5 A1.5 1.5 0 0 1 17.5 17 L4.5 17 A1.5 1.5 0 0 1 3 15.5 Z M21.8 10.5 L21.8 13.5";
pub const VOL0: &str = "M4 9.5 L7.5 9.5 L12 5.5 L12 18.5 L7.5 14.5 L4 14.5 Z M16 9.5 L21 14.5 M21 9.5 L16 14.5";
pub const VOL1: &str = "M4 9.5 L7.5 9.5 L12 5.5 L12 18.5 L7.5 14.5 L4 14.5 Z M15.5 9 A4.2 4.2 0 0 1 15.5 15";
pub const VOL2: &str = "M4 9.5 L7.5 9.5 L12 5.5 L12 18.5 L7.5 14.5 L4 14.5 Z M15.5 9 A4.2 4.2 0 0 1 15.5 15 M18.3 6.2 A8.2 8.2 0 0 1 18.3 17.8";
pub const CLOSE: &str = "M6 6 L18 18 M18 6 L6 18";
pub const EQUALS: &str = "M5.5 9 L18.5 9 M5.5 15 L18.5 15";
pub const PLUS: &str = "M12 5 L12 19 M5 12 L19 12";
pub const MINUS: &str = "M5 12 L19 12";
pub const PIN: &str = "M9 3.5 L15 3.5 L14.4 9.6 L17.5 13 L17.5 14.5 L6.5 14.5 L6.5 13 L9.6 9.6 Z M12 14.5 L12 21";
pub const POWER: &str = "M12 3.5 L12 11.5 M7 6.2 A8 8 0 1 0 17 6.2";
pub const LOCK: &str = "M5.5 11.5 A1 1 0 0 1 6.5 10.5 L17.5 10.5 A1 1 0 0 1 18.5 11.5 L18.5 19.5 A1 1 0 0 1 17.5 20.5 L6.5 20.5 A1 1 0 0 1 5.5 19.5 Z M8.2 10.5 L8.2 7.3 A3.8 3.8 0 0 1 15.8 7.3 L15.8 10.5";
pub const RESTART: &str = "M19.5 12 A7.5 7.5 0 1 1 17 6.4 M17.4 2.8 L17.4 6.8 L13.4 6.8";
pub const MOON: &str = "M20 14 A8.5 8.5 0 1 1 10 4 A6.8 6.8 0 0 0 20 14 Z";
pub const FOLDER: &str = "M3 7 A1.5 1.5 0 0 1 4.5 5.5 L9.5 5.5 L11.5 8 L19.5 8 A1.5 1.5 0 0 1 21 9.5 L21 17.5 A1.5 1.5 0 0 1 19.5 19 L4.5 19 A1.5 1.5 0 0 1 3 17.5 Z";
pub const WINDOW: &str = "M4 6 A1.5 1.5 0 0 1 5.5 4.5 L18.5 4.5 A1.5 1.5 0 0 1 20 6 L20 18 A1.5 1.5 0 0 1 18.5 19.5 L5.5 19.5 A1.5 1.5 0 0 1 4 18 Z M4 9 L20 9";
pub const TASKS: &str = "M4 19 L4 14 M9.3 19 L9.3 8 M14.6 19 L14.6 11 M20 19 L20 5";
pub const TIMER: &str = "M4 13.5 A8 8 0 1 0 20 13.5 A8 8 0 1 0 4 13.5 Z M12 13.5 L12 9 M9.5 2.8 L14.5 2.8";
pub const TRASH: &str = "M4.5 6.5 L19.5 6.5 M9 6.5 L9 4 L15 4 L15 6.5 M6.5 6.5 L7.4 20 L16.6 20 L17.5 6.5";
pub const TERMINAL: &str = "M5 7 L10 12 L5 17 M12 17.5 L19 17.5";
pub const PALETTE: &str = "M12 3.5 A8.5 8.5 0 1 0 12 20.5 C13.8 20.5 14 19 13.3 18 C12.5 16.8 13.2 15.2 14.8 15.2 L17 15.2 A3.5 3.5 0 0 0 20.5 11.6 A8.6 8.6 0 0 0 12 3.5 Z M7.6 12 L7.7 12 M9.4 8 L9.5 8 M14 7.4 L14.1 7.4";
pub const BRUSH: &str = "M20.2 3.8 C17.5 5.2 12.6 9.6 10.2 13 L12.4 15.2 C15.8 12.8 19.4 7.3 20.2 3.8 Z M10.2 13 C7.4 12.8 6 14.6 5.8 16.6 C5.7 18 4.8 19 3.5 19.4 C6.8 21 12.6 20 12.4 15.2";
pub const CORNERS: &str = "M4 9 L4 7 A3 3 0 0 1 7 4 L9 4 M15 4 L17 4 A3 3 0 0 1 20 7 L20 9 M20 15 L20 17 A3 3 0 0 1 17 20 L15 20 M9 20 L7 20 A3 3 0 0 1 4 17 L4 15";
pub const GRID: &str = "M4 4 L10 4 L10 10 L4 10 Z M14 4 L20 4 L20 10 L14 10 Z M4 14 L10 14 L10 20 L4 20 Z M14 14 L20 14 L20 20 L14 20 Z";
pub const SLIDERS: &str = "M4 7 L12 7 M17 7 L20 7 M12 7 A2.5 2.5 0 1 0 17 7 A2.5 2.5 0 1 0 12 7 Z M4 17 L7 17 M12 17 L20 17 M7 17 A2.5 2.5 0 1 0 12 17 A2.5 2.5 0 1 0 7 17 Z";
pub const HOME: &str = "M3 15 A1.5 1.5 0 0 1 4.5 13.5 L19.5 13.5 A1.5 1.5 0 0 1 21 15 L21 18 A1.5 1.5 0 0 1 19.5 19.5 L4.5 19.5 A1.5 1.5 0 0 1 3 18 Z M7 16.5 L7.1 16.5 M10.5 16.5 L10.6 16.5 M14 16.5 L17.5 16.5 M5 9.5 L19 9.5 M7 5.5 L17 5.5";
pub const INFO: &str = "M3.5 12 A8.5 8.5 0 1 0 20.5 12 A8.5 8.5 0 1 0 3.5 12 Z M12 11 L12 16 M12 7.8 L12 7.9";
pub const WEB: &str = "M9 5 L5 5 L5 19 L19 19 L19 15 M13 5 L19 5 L19 11 M19 5 L11 13";
// a window that pours into a dot
pub const POUR: &str = "M3.5 4.5 L20.5 4.5 C20.5 11 14 11.5 14 16 L10 16 C10 11.5 3.5 11 3.5 4.5 Z M12 20.4 L12 20.5";
pub const SKIP: &str = "#M5 5.6 C5 4.6 6 4.1 6.8 4.6 L15.4 11 C16 11.5 16 12.5 15.4 13 L6.8 19.4 C6 19.9 5 19.4 5 18.4 Z M17 5 L19.4 5 L19.4 19 L17 19 Z";
pub const RESET: &str = "M4.5 12 A7.5 7.5 0 1 0 7 6.4 M6.6 2.8 L6.6 6.8 L10.6 6.8";
pub const CLOUD: &str = "#M6.5 19 A4.6 4.6 0 0 1 6 9.9 A6.2 6.2 0 0 1 17.8 9.2 A5 5 0 0 1 17.5 19 Z";
pub const SUN: &str = "#M7.2 12 A4.8 4.8 0 1 0 16.8 12 A4.8 4.8 0 1 0 7.2 12 Z";
pub const SUN_RAYS: &str = "M12 2.5 L12 4.3 M12 19.7 L12 21.5 M2.5 12 L4.3 12 M19.7 12 L21.5 12 M5.3 5.3 L6.6 6.6 M17.4 17.4 L18.7 18.7 M5.3 18.7 L6.6 17.4 M17.4 6.6 L18.7 5.3";
pub const MOON_F: &str = "#M20 14 A8.5 8.5 0 1 1 10 4 A6.8 6.8 0 0 0 20 14 Z";
pub const RAIN: &str = "M8 18.5 L7 21.5 M12.5 18.5 L11.5 21.5 M17 18.5 L16 21.5";
pub const SNOW: &str = "M8 19 L8 19.1 M12 21.5 L12 21.6 M16 19 L16 19.1";
pub const FOG: &str = "M5 18.5 L19 18.5 M7.5 21.7 L16.5 21.7";
pub const FLASH: &str = "#M12.8 15.5 L9.4 19.8 L11.8 19.8 L10.8 23 L14.6 18.6 L12.1 18.6 Z";

pub const CHECK: &str = "M5 12.5 L10 17.5 L19.5 7";
pub const EYE: &str = "M2.5 12 C5 7.6 8.2 5.5 12 5.5 C15.8 5.5 19 7.6 21.5 12 C19 16.4 15.8 18.5 12 18.5 C8.2 18.5 5 16.4 2.5 12 Z M9 12 A3 3 0 1 0 15 12 A3 3 0 1 0 9 12 Z";
pub const EYE_OFF: &str = "M3.5 3.5 L20.5 20.5 M9.6 5.8 C10.4 5.6 11.2 5.5 12 5.5 C15.8 5.5 19 7.6 21.5 12 C20.8 13.2 20 14.3 19.2 15.2 M15.6 17.8 C14.5 18.3 13.3 18.5 12 18.5 C8.2 18.5 5 16.4 2.5 12 C3.7 9.9 5 8.4 6.5 7.3";
pub const SHIELD: &str = "M12 2.8 L19.5 5.6 L19.5 11.4 C19.5 16.1 16.5 19.6 12 21.2 C7.5 19.6 4.5 16.1 4.5 11.4 L4.5 5.6 Z M8.7 11.9 L11.2 14.4 L15.5 9.8";
pub const KEY: &str = "M3.5 15.5 A4.5 4.5 0 1 0 12.5 15.5 A4.5 4.5 0 1 0 3.5 15.5 Z M11.2 12.3 L20 3.5 M16.2 7.3 L19.2 10.3";
pub const CAMERA: &str = "M2.5 8.5 A2 2 0 0 1 4.5 6.5 L13.5 6.5 A2 2 0 0 1 15.5 8.5 L15.5 15.5 A2 2 0 0 1 13.5 17.5 L4.5 17.5 A2 2 0 0 1 2.5 15.5 Z M15.5 11 L21.5 7.5 L21.5 16.5 L15.5 13";
pub const EJECT: &str = "M12 5 L19 13.5 L5 13.5 Z M5 18.5 L19 18.5";
pub const GEAR: &str = "M10.37 5.19 L10.42 2.53 L13.58 2.53 L13.63 5.19 L15.66 6.03 L17.58 4.19 L19.81 6.42 L17.97 8.34 L18.81 10.37 L21.47 10.42 L21.47 13.58 L18.81 13.63 L17.97 15.66 L19.81 17.58 L17.58 19.81 L15.66 17.97 L13.63 18.81 L13.58 21.47 L10.42 21.47 L10.37 18.81 L8.34 17.97 L6.42 19.81 L4.19 17.58 L6.03 15.66 L5.19 13.63 L2.53 13.58 L2.53 10.42 L5.19 10.37 L6.03 8.34 L4.19 6.42 L6.42 4.19 L8.34 6.03 Z M9 12 A3 3 0 1 0 15 12 A3 3 0 1 0 9 12 Z";
pub const USER: &str = "M8 8 A4 4 0 1 0 16 8 A4 4 0 1 0 8 8 Z M4.5 20.5 C4.5 16.6 7.6 14.5 12 14.5 C16.4 14.5 19.5 16.6 19.5 20.5";
pub const DOC: &str = "M6 4.5 A1.5 1.5 0 0 1 7.5 3 L14 3 L18.5 7.5 L18.5 19.5 A1.5 1.5 0 0 1 17 21 L7.5 21 A1.5 1.5 0 0 1 6 19.5 Z M13.5 3.2 L13.5 8 L18.3 8 M9.5 12.5 L15 12.5 M9.5 16 L15 16";
pub const SAVE: &str = "M12 4 L12 14.5 M7.5 10.3 L12 14.8 L16.5 10.3 M4.5 19.5 L19.5 19.5";
pub const PHOTO: &str = "M3.5 6.5 A2 2 0 0 1 5.5 4.5 L18.5 4.5 A2 2 0 0 1 20.5 6.5 L20.5 17.5 A2 2 0 0 1 18.5 19.5 L5.5 19.5 A2 2 0 0 1 3.5 17.5 Z M4 17 L9.5 11.5 L14 16 L16 14 L20 18 M14.6 9 L14.7 9";
pub const ASK: &str = "M6 4.5 L18 4.5 A2.5 2.5 0 0 1 20.5 7 L20.5 14 A2.5 2.5 0 0 1 18 16.5 L12.5 16.5 L8 20 L8 16.5 L6 16.5 A2.5 2.5 0 0 1 3.5 14 L3.5 7 A2.5 2.5 0 0 1 6 4.5 M8 9 L16 9 M8 12.3 L13 12.3";
pub const OUT: &str = "M10 4 L6 4 A1.5 1.5 0 0 0 4.5 5.5 L4.5 18.5 A1.5 1.5 0 0 0 6 20 L10 20 M10 12 L20 12 M16 7.8 L20.2 12 L16 16.2";
pub const MONITOR: &str = "M3 6 A1.5 1.5 0 0 1 4.5 4.5 L19.5 4.5 A1.5 1.5 0 0 1 21 6 L21 15 A1.5 1.5 0 0 1 19.5 16.5 L4.5 16.5 A1.5 1.5 0 0 1 3 15 Z M8.5 20.5 L15.5 20.5 M12 16.5 L12 20.5";
pub const SPEAKER: &str = "M7 4.5 A1.5 1.5 0 0 1 8.5 3 L15.5 3 A1.5 1.5 0 0 1 17 4.5 L17 19.5 A1.5 1.5 0 0 1 15.5 21 L8.5 21 A1.5 1.5 0 0 1 7 19.5 Z M9.2 14.5 A2.8 2.8 0 1 0 14.8 14.5 A2.8 2.8 0 1 0 9.2 14.5 Z M12 7 L12 7.1";
pub const CLOCK: &str = "M3.5 12 A8.5 8.5 0 1 0 20.5 12 A8.5 8.5 0 1 0 3.5 12 Z M12 7 L12 12 L15.5 14";
pub const ADMIN: &str = "M12 2.8 L19.5 5.6 L19.5 11.4 C19.5 16.1 16.5 19.6 12 21.2 C7.5 19.6 4.5 16.1 4.5 11.4 L4.5 5.6 Z";
pub const WIFI1: &str = "M9 16.2 A4.4 4.4 0 0 1 15 16.2 M12 19.6 L12 19.7";
pub const WIFI2: &str = "M5.8 12.8 A9 9 0 0 1 18.2 12.8";
pub const WIFI3: &str = "M2.5 9.2 A14 14 0 0 1 21.5 9.2";
pub const CPU_S: &str = "M7.5 5.5 L16.5 5.5 A2 2 0 0 1 18.5 7.5 L18.5 16.5 A2 2 0 0 1 16.5 18.5 L7.5 18.5 A2 2 0 0 1 5.5 16.5 L5.5 7.5 A2 2 0 0 1 7.5 5.5 Z M12 2 L12 5 M12 19 L12 22 M2 12 L5 12 M19 12 L22 12 M11 11 L13 11 L13 13 L11 13 Z";
pub const GPU_S: &str = "M3 5 L3 19.5 M3 7 L19 7 A2 2 0 0 1 21 9 L21 14.5 A2 2 0 0 1 19 16.5 L3 16.5 M10.4 11.75 A2.1 2.1 0 1 0 14.6 11.75 A2.1 2.1 0 1 0 10.4 11.75 Z";
pub const RAM_S: &str = "M4 6.5 L20 6.5 A1.2 1.2 0 0 1 21.2 7.7 L21.2 14 L2.8 14 L2.8 7.7 A1.2 1.2 0 0 1 4 6.5 Z M6.5 17.5 L6.5 19 M12 17.5 L12 19 M17.5 17.5 L17.5 19";
pub const DISK_S: &str = "M5.5 5.5 L18.5 5.5 L21.3 13 L21.3 17 A1.5 1.5 0 0 1 19.8 18.5 L4.2 18.5 A1.5 1.5 0 0 1 2.7 17 L2.7 13 Z M2.7 13 L21.3 13";

type P = (f32, f32);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Seg {
    M(P),
    L(P),
    C(P, P, P),
    A(P, f32, bool, bool, P),
    Z,
}

// reads the path text of an svg, big and small letters
fn parse(d: &str) -> Vec<Seg> {
    let d = d.trim_start_matches(['#', '%']);
    let b = d.as_bytes();
    let mut i = 0;
    let gap = |i: &mut usize| {
        while *i < b.len() && (b[*i] == b' ' || b[*i] == b',') {
            *i += 1;
        }
    };
    let num = |i: &mut usize| -> f32 {
        gap(i);
        let s = *i;
        let mut dot = false;
        while *i < b.len() && (b[*i].is_ascii_digit() || b[*i] == b'.' && !dot || b[*i] == b'-' && *i == s) {
            dot |= b[*i] == b'.';
            *i += 1;
        }
        d[s..*i].parse().unwrap_or(0.0)
    };
    let flag = |i: &mut usize| -> bool {
        gap(i);
        *i += 1;
        b[*i - 1] == b'1'
    };
    let (mut cmd, mut at, mut from, mut bend) = (b'M', (0.0, 0.0), (0.0, 0.0), None);
    let mut out = vec![];
    loop {
        gap(&mut i);
        if i >= b.len() {
            return out;
        }
        if b[i].is_ascii_alphabetic() {
            cmd = b[i];
            i += 1;
        }
        let o = if cmd.is_ascii_lowercase() { at } else { (0.0, 0.0) };
        let start = i;
        let mut xy = || -> P {
            let x = num(&mut i);
            (o.0 + x, o.1 + num(&mut i))
        };
        let mut next = None;
        match cmd.to_ascii_uppercase() {
            b'M' => {
                at = xy();
                from = at;
                cmd = if cmd == b'm' { b'l' } else { b'L' };
                out.push(Seg::M(at));
            }
            b'L' => {
                at = xy();
                out.push(Seg::L(at));
            }
            b'H' => {
                at.0 = o.0 + num(&mut i);
                out.push(Seg::L(at));
            }
            b'V' => {
                at.1 = o.1 + num(&mut i);
                out.push(Seg::L(at));
            }
            c @ (b'C' | b'S') => {
                let p1 = if c == b'C' { xy() } else { bend.map(|p: P| (2.0 * at.0 - p.0, 2.0 * at.1 - p.1)).unwrap_or(at) };
                let (p2, p3) = (xy(), xy());
                out.push(Seg::C(p1, p2, p3));
                at = p3;
                next = Some(p2);
            }
            b'A' => {
                let r = (num(&mut i), num(&mut i));
                let turn = num(&mut i);
                let (big, way) = (flag(&mut i), flag(&mut i));
                let x = num(&mut i);
                at = (o.0 + x, o.1 + num(&mut i));
                out.push(Seg::A(r, turn, big, way, at));
            }
            _ => {
                at = from;
                out.push(Seg::Z);
            }
        }
        bend = next;
        if i == start && cmd.to_ascii_uppercase() != b'Z' {
            return out;
        }
    }
}

// Scales to k pixels per unit and moves straight lines onto whole pixels.
// w = line width in pixels, 0 for filled shapes.
fn fit(v: &mut [Seg], k: f32, w: f32, snap: bool) {
    let (mut xs, mut ys): (Vec<f32>, Vec<f32>) = (vec![], vec![]);
    let (mut at, mut from) = ((0.0, 0.0), (0.0, 0.0));
    for s in v.iter() {
        let to = match *s {
            Seg::M(p) => {
                (at, from) = (p, p);
                continue;
            }
            Seg::L(p) => p,
            Seg::Z => from,
            Seg::C(_, _, p) | Seg::A(.., p) => {
                at = p;
                continue;
            }
        };
        let (dx, dy) = ((at.0 - to.0).abs(), (at.1 - to.1).abs());
        if snap && dx < 0.01 && dy > 1.0 {
            xs.push(to.0);
        }
        if snap && dy < 0.01 && dx > 1.0 {
            ys.push(to.1);
        }
        at = to;
    }
    let one = |v: f32, on: &[f32]| if on.iter().any(|o| (o - v).abs() < 0.01) { (v * k - w / 2.0).round() + w / 2.0 } else { v * k };
    let mv = |p: P| (one(p.0, &xs), one(p.1, &ys));
    for s in v.iter_mut() {
        *s = match *s {
            Seg::M(p) => Seg::M(mv(p)),
            Seg::L(p) => Seg::L(mv(p)),
            Seg::C(a, b, c) => Seg::C(mv(a), mv(b), mv(c)),
            Seg::A(r, t, big, way, p) => Seg::A((r.0 * k, r.1 * k), t, big, way, mv(p)),
            Seg::Z => Seg::Z,
        };
    }
}

// size = None keeps the 24x24 grid, Some((k, w)) makes a copy that sits on the pixels
pub fn build(f: &ID2D1Factory1, d: &str, size: Option<(f32, f32)>) -> Result<ID2D1PathGeometry1> {
    let mut v = parse(d);
    if let Some((k, w)) = size {
        fit(&mut v, k, w, !d.starts_with('%'));
    }
    unsafe {
        let p = f.CreatePathGeometry()?;
        let s = p.Open()?;
        s.SetFillMode(if d.starts_with('%') { D2D1_FILL_MODE_ALTERNATE } else { D2D1_FILL_MODE_WINDING });
        let begin = if d.starts_with(['#', '%']) { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW };
        let (mut open, mut from) = (false, (0.0, 0.0));
        for g in v {
            if let Seg::M(a) = g {
                if open {
                    s.EndFigure(D2D1_FIGURE_END_OPEN);
                }
                s.BeginFigure(v2(a.0, a.1), begin);
                (open, from) = (true, a);
                continue;
            }
            // after a close the next piece starts where the last one did
            if !open {
                s.BeginFigure(v2(from.0, from.1), begin);
                open = true;
            }
            match g {
                Seg::L(a) => s.AddLine(v2(a.0, a.1)),
                Seg::C(a, b, c) => s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v2(a.0, a.1), point2: v2(b.0, b.1), point3: v2(c.0, c.1) }),
                Seg::A(r, turn, big, way, a) => s.AddArc(&D2D1_ARC_SEGMENT {
                    point: v2(a.0, a.1),
                    size: D2D_SIZE_F { width: r.0, height: r.1 },
                    rotationAngle: turn,
                    sweepDirection: if way { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
                    arcSize: if big { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                }),
                _ => {
                    s.EndFigure(D2D1_FIGURE_END_CLOSED);
                    open = false;
                }
            }
        }
        if open {
            s.EndFigure(D2D1_FIGURE_END_OPEN);
        }
        s.Close()?;
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths() {
        assert_eq!(parse("m1 2 3-.5.5.5h2V9z"), vec![Seg::M((1.0, 2.0)), Seg::L((4.0, 1.5)), Seg::L((4.5, 2.0)), Seg::L((6.5, 2.0)), Seg::L((6.5, 9.0)), Seg::Z]);
        assert_eq!(parse("M0 0a5 5 0 0 1-.5 4.9"), vec![Seg::M((0.0, 0.0)), Seg::A((5.0, 5.0), 0.0, false, true, (-0.5, 4.9))]);
        // a line 1.5 px wide has one edge exactly on a pixel
        let mut v = parse("M4 9.5 L12 9.5");
        fit(&mut v, 0.7, 1.5, true);
        let Seg::L(p) = v[1] else { panic!() };
        assert!(((p.1 - 0.75).fract()).abs() < 0.001, "{p:?}");
    }
}
