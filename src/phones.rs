//! Catálogo de designs de chassi para aparelhos Android suportados e correspondência local.
//! A seleção visual não altera identidade de sessão, serial, transporte nem autorizações ADB.

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Brand {
    Samsung,
    Xiaomi,
    Google,
    Motorola,
    Bbke,
    Other,
}

impl Brand {
    pub const ALL: [Self; 6] = [
        Self::Samsung,
        Self::Xiaomi,
        Self::Google,
        Self::Motorola,
        Self::Bbke,
        Self::Other,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Samsung => "Samsung",
            Self::Xiaomi => "Xiaomi / Redmi / POCO",
            Self::Google => "Google Pixel",
            Self::Motorola => "Motorola",
            Self::Bbke => "OnePlus / OPPO / Realme",
            Self::Other => "Gaming & Especiais",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Samsung => "Samsung",
            Self::Xiaomi => "Xiaomi/POCO",
            Self::Google => "Pixel",
            Self::Motorola => "Motorola",
            Self::Bbke => "OnePlus/OPPO",
            Self::Other => "Especiais",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CameraLayout {
    TopBezel,
    CenterPunchHole,
    TopLeftPunchHole,
    TopRightPunchHole,
    PillIsland,
    Teardrop,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonLayout {
    Standard,
    KeyIslandRight,
    PixelRightStack,
    AlertSliderLeft,
    GamingTriggers,
    CameraShutter,
    RuggedKeys,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ChassisDetail {
    None,
    SPen,
    FoldHinge,
    FlipHinge,
    IrBlaster,
    NothingGlyphs,
    ArmorBumpers,
    GamerAccent,
}

#[derive(Clone, Copy)]
pub struct PhoneDesign {
    pub id: &'static str,
    pub name: &'static str,
    pub brand: Brand,
    pub subtitle: &'static str,
    pub frame_rgb: [u8; 3],
    pub bevel_rgb: [u8; 3],
    pub power_accent_rgb: Option<[u8; 3]>,
    pub glow_rgb: [u8; 3],
    pub outer_radius: u8,
    pub side_bezel: f32,
    pub top_bezel: f32,
    pub bottom_bezel: f32,
    pub portrait_aspect: Option<f32>,
    pub camera: CameraLayout,
    pub buttons: ButtonLayout,
    pub detail: ChassisDetail,
}

pub const GENERIC_ID: &str = "vectra-generic";

pub const DESIGNS: &[PhoneDesign] = &[
    // --- Samsung (12) ---
    PhoneDesign {
        id: "galaxy-s24-ultra",
        name: "Galaxy S24 Ultra",
        brand: Brand::Samsung,
        subtitle: "Titânio reto · cantos quadrados · S-Pen",
        frame_rgb: [108, 111, 116],
        bevel_rgb: [164, 168, 174],
        power_accent_rgb: None,
        glow_rgb: [148, 184, 212],
        outer_radius: 9,
        side_bezel: 9.5,
        top_bezel: 17.0,
        bottom_bezel: 16.0,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::SPen,
    },
    PhoneDesign {
        id: "galaxy-s24-plus",
        name: "Galaxy S24 / S24+",
        brand: Brand::Samsung,
        subtitle: "Alumínio Armor · bordas simétricas · Infinity-O",
        frame_rgb: [52, 58, 70],
        bevel_rgb: [98, 110, 128],
        power_accent_rgb: None,
        glow_rgb: [88, 178, 224],
        outer_radius: 26,
        side_bezel: 9.5,
        top_bezel: 17.5,
        bottom_bezel: 16.5,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "galaxy-s23-ultra",
        name: "Galaxy S23 Ultra",
        brand: Brand::Samsung,
        subtitle: "Phantom Black · perfil chanfrado · S-Pen",
        frame_rgb: [44, 48, 56],
        bevel_rgb: [88, 96, 110],
        power_accent_rgb: None,
        glow_rgb: [78, 206, 164],
        outer_radius: 10,
        side_bezel: 10.0,
        top_bezel: 18.0,
        bottom_bezel: 17.0,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::SPen,
    },
    PhoneDesign {
        id: "galaxy-s23-fe",
        name: "Galaxy S23 / S22 / S21",
        brand: Brand::Samsung,
        subtitle: "Grafite acetinado · furo central · moldura clássica",
        frame_rgb: [64, 72, 86],
        bevel_rgb: [116, 128, 148],
        power_accent_rgb: None,
        glow_rgb: [76, 208, 170],
        outer_radius: 25,
        side_bezel: 10.5,
        top_bezel: 18.5,
        bottom_bezel: 18.5,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "galaxy-a55",
        name: "Galaxy A55 / A54 5G",
        brand: Brand::Samsung,
        subtitle: "Alumínio escovado · Key Island lateral · furo central",
        frame_rgb: [62, 74, 94],
        bevel_rgb: [112, 132, 160],
        power_accent_rgb: None,
        glow_rgb: [96, 172, 240],
        outer_radius: 25,
        side_bezel: 11.0,
        top_bezel: 19.0,
        bottom_bezel: 20.0,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::KeyIslandRight,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "galaxy-a35",
        name: "Galaxy A35 / A25 5G",
        brand: Brand::Samsung,
        subtitle: "Grafite gelo · Key Island · borda inferior discreta",
        frame_rgb: [72, 84, 102],
        bevel_rgb: [122, 138, 162],
        power_accent_rgb: None,
        glow_rgb: [116, 194, 242],
        outer_radius: 24,
        side_bezel: 11.0,
        top_bezel: 19.5,
        bottom_bezel: 21.0,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::KeyIslandRight,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "galaxy-a15",
        name: "Galaxy A15 / A05s",
        brand: Brand::Samsung,
        subtitle: "Azul escuro fosco · gota superior · base reforçada",
        frame_rgb: [46, 52, 64],
        bevel_rgb: [82, 92, 112],
        power_accent_rgb: None,
        glow_rgb: [84, 168, 214],
        outer_radius: 23,
        side_bezel: 11.5,
        top_bezel: 20.0,
        bottom_bezel: 22.0,
        portrait_aspect: None,
        camera: CameraLayout::Teardrop,
        buttons: ButtonLayout::KeyIslandRight,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "galaxy-z-fold6",
        name: "Galaxy Z Fold 5 / 6",
        brand: Brand::Samsung,
        subtitle: "Dobrável · lombada metálica esquerda · cantos retos",
        frame_rgb: [58, 63, 74],
        bevel_rgb: [116, 126, 142],
        power_accent_rgb: None,
        glow_rgb: [94, 198, 192],
        outer_radius: 15,
        side_bezel: 11.0,
        top_bezel: 18.0,
        bottom_bezel: 17.0,
        portrait_aspect: Some(12.0 / 19.5),
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::FoldHinge,
    },
    PhoneDesign {
        id: "galaxy-z-flip6",
        name: "Galaxy Z Flip 5 / 6",
        brand: Brand::Samsung,
        subtitle: "Clamshell dobrável · juntas laterais · perfil plano",
        frame_rgb: [68, 72, 84],
        bevel_rgb: [130, 138, 156],
        power_accent_rgb: None,
        glow_rgb: [134, 186, 245],
        outer_radius: 24,
        side_bezel: 10.5,
        top_bezel: 18.5,
        bottom_bezel: 18.5,
        portrait_aspect: Some(9.0 / 21.0),
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::FlipHinge,
    },
    PhoneDesign {
        id: "galaxy-note20-ultra",
        name: "Galaxy Note 20 Ultra",
        brand: Brand::Samsung,
        subtitle: "Mystic Bronze · cantos retos · S-Pen bronze",
        frame_rgb: [122, 98, 92],
        bevel_rgb: [182, 150, 142],
        power_accent_rgb: Some([198, 154, 140]),
        glow_rgb: [216, 166, 136],
        outer_radius: 9,
        side_bezel: 10.0,
        top_bezel: 18.0,
        bottom_bezel: 17.5,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::SPen,
    },
    PhoneDesign {
        id: "galaxy-s10",
        name: "Galaxy S10 / S10+",
        brand: Brand::Samsung,
        subtitle: "Cerâmica escura · recorte superior direito",
        frame_rgb: [56, 62, 72],
        bevel_rgb: [126, 138, 154],
        power_accent_rgb: None,
        glow_rgb: [82, 198, 196],
        outer_radius: 24,
        side_bezel: 10.0,
        top_bezel: 18.5,
        bottom_bezel: 19.0,
        portrait_aspect: None,
        camera: CameraLayout::TopRightPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "galaxy-tab-s9",
        name: "Galaxy Tab S9 / Tablet",
        brand: Brand::Samsung,
        subtitle: "Tablet alumínio grafite · moldura uniforme · sem recorte",
        frame_rgb: [72, 78, 88],
        bevel_rgb: [128, 136, 150],
        power_accent_rgb: None,
        glow_rgb: [90, 184, 240],
        outer_radius: 18,
        side_bezel: 13.5,
        top_bezel: 22.0,
        bottom_bezel: 20.0,
        portrait_aspect: Some(11.0 / 16.0),
        camera: CameraLayout::TopBezel,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::None,
    },
    // --- Xiaomi / Redmi / POCO (10) ---
    PhoneDesign {
        id: "xiaomi-14-ultra",
        name: "Xiaomi 14 Ultra",
        brand: Brand::Xiaomi,
        subtitle: "Titânio fotográfico · sensor IR superior · friso vermelho",
        frame_rgb: [46, 50, 58],
        bevel_rgb: [126, 134, 148],
        power_accent_rgb: Some([224, 92, 92]),
        glow_rgb: [198, 126, 118],
        outer_radius: 24,
        side_bezel: 10.0,
        top_bezel: 18.0,
        bottom_bezel: 17.5,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::IrBlaster,
    },
    PhoneDesign {
        id: "xiaomi-14",
        name: "Xiaomi 14 / 14 Pro",
        brand: Brand::Xiaomi,
        subtitle: "Aço escuro polido · bordas finas · sensor IR",
        frame_rgb: [58, 64, 76],
        bevel_rgb: [134, 146, 166],
        power_accent_rgb: None,
        glow_rgb: [76, 214, 174],
        outer_radius: 24,
        side_bezel: 9.5,
        top_bezel: 17.5,
        bottom_bezel: 17.0,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::IrBlaster,
    },
    PhoneDesign {
        id: "xiaomi-13",
        name: "Xiaomi 13 / 13 Pro / 12",
        brand: Brand::Xiaomi,
        subtitle: "Aro cromado brilhante · furo central · IR",
        frame_rgb: [82, 90, 104],
        bevel_rgb: [158, 170, 188],
        power_accent_rgb: None,
        glow_rgb: [96, 198, 224],
        outer_radius: 25,
        side_bezel: 10.0,
        top_bezel: 18.0,
        bottom_bezel: 18.0,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::IrBlaster,
    },
    PhoneDesign {
        id: "redmi-note-13-pro",
        name: "Redmi Note 13 Pro / Pro+",
        brand: Brand::Xiaomi,
        subtitle: "Obsidiana plano · tela simétrica · sensor IR superior",
        frame_rgb: [48, 56, 68],
        bevel_rgb: [96, 110, 130],
        power_accent_rgb: None,
        glow_rgb: [72, 214, 168],
        outer_radius: 24,
        side_bezel: 10.0,
        top_bezel: 18.0,
        bottom_bezel: 18.5,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::IrBlaster,
    },
    PhoneDesign {
        id: "redmi-note-12",
        name: "Redmi Note 12 / 11 / 10",
        brand: Brand::Xiaomi,
        subtitle: "Grafite fosco · queixo sutil · IR blaster",
        frame_rgb: [56, 62, 74],
        bevel_rgb: [104, 116, 136],
        power_accent_rgb: None,
        glow_rgb: [92, 184, 245],
        outer_radius: 24,
        side_bezel: 10.5,
        top_bezel: 18.5,
        bottom_bezel: 20.5,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::IrBlaster,
    },
    PhoneDesign {
        id: "redmi-13c",
        name: "Redmi 13C / 12 / A3",
        brand: Brand::Xiaomi,
        subtitle: "Fosco clássico · gota superior · moldura larga inferior",
        frame_rgb: [48, 54, 66],
        bevel_rgb: [88, 98, 118],
        power_accent_rgb: None,
        glow_rgb: [88, 174, 212],
        outer_radius: 23,
        side_bezel: 11.5,
        top_bezel: 19.5,
        bottom_bezel: 22.0,
        portrait_aspect: None,
        camera: CameraLayout::Teardrop,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "poco-f6-pro",
        name: "POCO F6 Pro / F5 Pro",
        brand: Brand::Xiaomi,
        subtitle: "Carbono aveludado · botão POCO amarelo · IR",
        frame_rgb: [44, 48, 56],
        bevel_rgb: [98, 106, 120],
        power_accent_rgb: Some([244, 192, 52]),
        glow_rgb: [242, 188, 66],
        outer_radius: 24,
        side_bezel: 10.0,
        top_bezel: 18.0,
        bottom_bezel: 18.0,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::IrBlaster,
    },
    PhoneDesign {
        id: "poco-f5",
        name: "POCO F5 / F6",
        brand: Brand::Xiaomi,
        subtitle: "Grafite ultrafino · detalhe amarelo no botão · IR",
        frame_rgb: [52, 58, 68],
        bevel_rgb: [106, 118, 136],
        power_accent_rgb: Some([244, 192, 52]),
        glow_rgb: [236, 188, 72],
        outer_radius: 24,
        side_bezel: 9.5,
        top_bezel: 17.5,
        bottom_bezel: 17.5,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::IrBlaster,
    },
    PhoneDesign {
        id: "poco-x6-pro",
        name: "POCO X6 Pro / X5 / M6",
        brand: Brand::Xiaomi,
        subtitle: "Racing Black · laterais retas · tecla amarela",
        frame_rgb: [42, 46, 54],
        bevel_rgb: [92, 100, 114],
        power_accent_rgb: Some([244, 192, 52]),
        glow_rgb: [240, 182, 74],
        outer_radius: 23,
        side_bezel: 10.5,
        top_bezel: 18.5,
        bottom_bezel: 19.5,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::IrBlaster,
    },
    PhoneDesign {
        id: "xiaomi-pad-6",
        name: "Xiaomi Pad 6 / Redmi Pad",
        brand: Brand::Xiaomi,
        subtitle: "Alumínio unibody · bordas largas simétricas",
        frame_rgb: [76, 84, 96],
        bevel_rgb: [134, 146, 162],
        power_accent_rgb: None,
        glow_rgb: [92, 184, 245],
        outer_radius: 16,
        side_bezel: 13.5,
        top_bezel: 22.0,
        bottom_bezel: 20.0,
        portrait_aspect: Some(11.0 / 16.0),
        camera: CameraLayout::TopBezel,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::None,
    },
    // --- Google Pixel (7) ---
    PhoneDesign {
        id: "pixel-9-pro",
        name: "Google Pixel 9 Pro / XL",
        brand: Brand::Google,
        subtitle: "Alumínio plano · botões à direita · cantos suaves Pixel",
        frame_rgb: [64, 68, 76],
        bevel_rgb: [128, 134, 146],
        power_accent_rgb: None,
        glow_rgb: [108, 206, 178],
        outer_radius: 28,
        side_bezel: 10.0,
        top_bezel: 18.0,
        bottom_bezel: 17.5,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::PixelRightStack,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "pixel-9",
        name: "Google Pixel 9",
        brand: Brand::Google,
        subtitle: "Acetinado plano · energia acima do volume à direita",
        frame_rgb: [74, 80, 90],
        bevel_rgb: [134, 142, 156],
        power_accent_rgb: None,
        glow_rgb: [92, 212, 176],
        outer_radius: 28,
        side_bezel: 10.5,
        top_bezel: 18.5,
        bottom_bezel: 18.5,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::PixelRightStack,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "pixel-8-pro",
        name: "Google Pixel 8 Pro",
        brand: Brand::Google,
        subtitle: "Aro polido · cantos arredondados · pilha direita",
        frame_rgb: [56, 68, 84],
        bevel_rgb: [118, 136, 162],
        power_accent_rgb: None,
        glow_rgb: [98, 178, 242],
        outer_radius: 27,
        side_bezel: 10.0,
        top_bezel: 18.5,
        bottom_bezel: 18.0,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::PixelRightStack,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "pixel-8",
        name: "Google Pixel 8 / 8a",
        brand: Brand::Google,
        subtitle: "Obsidiana fosco · compacto arredondado · pilha direita",
        frame_rgb: [50, 56, 66],
        bevel_rgb: [98, 108, 126],
        power_accent_rgb: None,
        glow_rgb: [76, 208, 168],
        outer_radius: 28,
        side_bezel: 10.5,
        top_bezel: 19.0,
        bottom_bezel: 19.0,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::PixelRightStack,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "pixel-7-pro",
        name: "Google Pixel 7 / 7 Pro",
        brand: Brand::Google,
        subtitle: "Aço escovado frio · teclas à direita · furo central",
        frame_rgb: [84, 90, 100],
        bevel_rgb: [148, 156, 170],
        power_accent_rgb: None,
        glow_rgb: [122, 198, 192],
        outer_radius: 26,
        side_bezel: 10.5,
        top_bezel: 18.5,
        bottom_bezel: 18.5,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::PixelRightStack,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "pixel-6",
        name: "Google Pixel 6 / 6a / 7a",
        brand: Brand::Google,
        subtitle: "Stormy Black · moldura clássica · pilha à direita",
        frame_rgb: [48, 54, 62],
        bevel_rgb: [94, 104, 118],
        power_accent_rgb: None,
        glow_rgb: [88, 192, 168],
        outer_radius: 24,
        side_bezel: 11.0,
        top_bezel: 19.5,
        bottom_bezel: 20.5,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::PixelRightStack,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "pixel-5",
        name: "Google Pixel 5 / 4a",
        brand: Brand::Google,
        subtitle: "Just Black fosco · câmera superior esquerda · pilha direita",
        frame_rgb: [44, 48, 56],
        bevel_rgb: [82, 90, 104],
        power_accent_rgb: Some([212, 220, 232]),
        glow_rgb: [82, 206, 172],
        outer_radius: 24,
        side_bezel: 10.5,
        top_bezel: 18.0,
        bottom_bezel: 18.0,
        portrait_aspect: None,
        camera: CameraLayout::TopLeftPunchHole,
        buttons: ButtonLayout::PixelRightStack,
        detail: ChassisDetail::None,
    },
    // --- Motorola (5) ---
    PhoneDesign {
        id: "moto-edge-50-ultra",
        name: "Motorola Edge 50 Ultra / Pro",
        brand: Brand::Motorola,
        subtitle: "Titânio champanhe · curvas fluidas · furo central",
        frame_rgb: [104, 94, 88],
        bevel_rgb: [164, 148, 138],
        power_accent_rgb: None,
        glow_rgb: [216, 176, 136],
        outer_radius: 26,
        side_bezel: 9.5,
        top_bezel: 17.5,
        bottom_bezel: 17.0,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "moto-edge-40",
        name: "Motorola Edge 40 / 30 Pro",
        brand: Brand::Motorola,
        subtitle: "Eclipse fosco · aro fino metálico · furo central",
        frame_rgb: [52, 58, 70],
        bevel_rgb: [104, 114, 134],
        power_accent_rgb: None,
        glow_rgb: [88, 178, 240],
        outer_radius: 25,
        side_bezel: 10.0,
        top_bezel: 18.0,
        bottom_bezel: 18.0,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "moto-g84",
        name: "Motorola Moto G84 / G73",
        brand: Brand::Motorola,
        subtitle: "Azul meia-noite plano · laterais escovadas",
        frame_rgb: [56, 68, 88],
        bevel_rgb: [102, 120, 148],
        power_accent_rgb: None,
        glow_rgb: [94, 186, 236],
        outer_radius: 24,
        side_bezel: 10.5,
        top_bezel: 18.5,
        bottom_bezel: 20.0,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "moto-g54",
        name: "Motorola Moto G54 / G24 / E",
        brand: Brand::Motorola,
        subtitle: "Índigo grafite · queixo clássico Moto · furo central",
        frame_rgb: [48, 54, 68],
        bevel_rgb: [88, 98, 120],
        power_accent_rgb: None,
        glow_rgb: [82, 168, 224],
        outer_radius: 23,
        side_bezel: 11.0,
        top_bezel: 19.5,
        bottom_bezel: 21.5,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "moto-razr-50",
        name: "Motorola Razr 40 / 50 Ultra",
        brand: Brand::Motorola,
        subtitle: "Dobrável clamshell · entalhes de dobra nas laterais",
        frame_rgb: [52, 56, 66],
        bevel_rgb: [110, 118, 134],
        power_accent_rgb: None,
        glow_rgb: [104, 198, 240],
        outer_radius: 25,
        side_bezel: 10.0,
        top_bezel: 18.5,
        bottom_bezel: 18.0,
        portrait_aspect: Some(9.0 / 21.0),
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::FlipHinge,
    },
    // --- OnePlus / OPPO / Realme (6) ---
    PhoneDesign {
        id: "oneplus-12",
        name: "OnePlus 12 / 12R",
        brand: Brand::Bbke,
        subtitle: "Esmeralda titânio · Alert Slider lateral · furo central",
        frame_rgb: [52, 74, 70],
        bevel_rgb: [104, 146, 136],
        power_accent_rgb: Some([224, 96, 96]),
        glow_rgb: [72, 214, 168],
        outer_radius: 26,
        side_bezel: 9.5,
        top_bezel: 17.5,
        bottom_bezel: 17.0,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::AlertSliderLeft,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "oneplus-11",
        name: "OnePlus 11 / Nord 3",
        brand: Brand::Bbke,
        subtitle: "Preto vulcânico · Alert Slider · bordas simétricas",
        frame_rgb: [46, 52, 60],
        bevel_rgb: [96, 108, 122],
        power_accent_rgb: Some([224, 96, 96]),
        glow_rgb: [84, 206, 174],
        outer_radius: 25,
        side_bezel: 10.0,
        top_bezel: 18.0,
        bottom_bezel: 18.0,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::AlertSliderLeft,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "oneplus-10-pro",
        name: "OnePlus 10 Pro / 9 Pro",
        brand: Brand::Bbke,
        subtitle: "Alert Slider clássico · furo superior esquerdo",
        frame_rgb: [50, 56, 66],
        bevel_rgb: [104, 114, 130],
        power_accent_rgb: None,
        glow_rgb: [78, 204, 170],
        outer_radius: 25,
        side_bezel: 10.0,
        top_bezel: 18.0,
        bottom_bezel: 18.5,
        portrait_aspect: None,
        camera: CameraLayout::TopLeftPunchHole,
        buttons: ButtonLayout::AlertSliderLeft,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "oppo-find-x7",
        name: "OPPO Find X7 / Reno 11",
        brand: Brand::Bbke,
        subtitle: "Aço champanhe · aro fino · furo central",
        frame_rgb: [88, 86, 84],
        bevel_rgb: [148, 144, 138],
        power_accent_rgb: None,
        glow_rgb: [164, 206, 186],
        outer_radius: 26,
        side_bezel: 9.5,
        top_bezel: 17.5,
        bottom_bezel: 17.5,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "oppo-a79",
        name: "OPPO A79 / A58 / A78",
        brand: Brand::Bbke,
        subtitle: "Preto acetinado · laterais planas · base discreta",
        frame_rgb: [52, 58, 68],
        bevel_rgb: [96, 108, 124],
        power_accent_rgb: None,
        glow_rgb: [82, 192, 198],
        outer_radius: 24,
        side_bezel: 10.5,
        top_bezel: 19.0,
        bottom_bezel: 20.5,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "realme-gt6",
        name: "Realme GT 6 / 12 Pro+",
        brand: Brand::Bbke,
        subtitle: "Prata titânio fluido · brilho metálico · furo central",
        frame_rgb: [90, 98, 110],
        bevel_rgb: [162, 174, 192],
        power_accent_rgb: None,
        glow_rgb: [96, 212, 182],
        outer_radius: 25,
        side_bezel: 10.0,
        top_bezel: 18.0,
        bottom_bezel: 18.0,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::None,
    },
    // --- Gaming & Especiais (10) ---
    PhoneDesign {
        id: "rog-phone-8",
        name: "ASUS ROG Phone 8 / 7",
        brand: Brand::Other,
        subtitle: "Gamer · AirTriggers laterais · friso gamer · sem recorte",
        frame_rgb: [48, 52, 62],
        bevel_rgb: [108, 114, 130],
        power_accent_rgb: Some([232, 88, 96]),
        glow_rgb: [232, 96, 106],
        outer_radius: 14,
        side_bezel: 11.0,
        top_bezel: 22.0,
        bottom_bezel: 20.0,
        portrait_aspect: None,
        camera: CameraLayout::TopBezel,
        buttons: ButtonLayout::GamingTriggers,
        detail: ChassisDetail::GamerAccent,
    },
    PhoneDesign {
        id: "zenfone-10",
        name: "ASUS Zenfone 10 / 11",
        brand: Brand::Other,
        subtitle: "Compacto fosco · tecla ciano · furo superior esquerdo",
        frame_rgb: [52, 60, 72],
        bevel_rgb: [102, 116, 136],
        power_accent_rgb: Some([78, 196, 242]),
        glow_rgb: [88, 192, 242],
        outer_radius: 23,
        side_bezel: 10.5,
        top_bezel: 18.0,
        bottom_bezel: 18.5,
        portrait_aspect: None,
        camera: CameraLayout::TopLeftPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "nothing-phone-2",
        name: "Nothing Phone (2) / (1)",
        brand: Brand::Other,
        subtitle: "Alumínio fumê · filetes Glyph iluminados · borda simétrica",
        frame_rgb: [80, 84, 92],
        bevel_rgb: [148, 154, 166],
        power_accent_rgb: Some([220, 226, 236]),
        glow_rgb: [216, 224, 238],
        outer_radius: 28,
        side_bezel: 10.0,
        top_bezel: 18.0,
        bottom_bezel: 17.5,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::NothingGlyphs,
    },
    PhoneDesign {
        id: "nothing-phone-2a",
        name: "Nothing Phone (2a)",
        brand: Brand::Other,
        subtitle: "Grafite translúcido · detalhes Glyph · cantos amplos",
        frame_rgb: [56, 60, 68],
        bevel_rgb: [116, 122, 136],
        power_accent_rgb: Some([204, 212, 224]),
        glow_rgb: [188, 204, 222],
        outer_radius: 27,
        side_bezel: 10.5,
        top_bezel: 18.5,
        bottom_bezel: 18.5,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::NothingGlyphs,
    },
    PhoneDesign {
        id: "xperia-1-vi",
        name: "Sony Xperia 1 V / VI",
        brand: Brand::Other,
        subtitle: "Monolito 21:9 · disparador de câmera · sem recorte na tela",
        frame_rgb: [44, 48, 56],
        bevel_rgb: [96, 104, 118],
        power_accent_rgb: None,
        glow_rgb: [108, 178, 228],
        outer_radius: 12,
        side_bezel: 10.5,
        top_bezel: 23.0,
        bottom_bezel: 21.0,
        portrait_aspect: Some(9.0 / 21.0),
        camera: CameraLayout::TopBezel,
        buttons: ButtonLayout::CameraShutter,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "honor-magic6",
        name: "HONOR Magic6 / 200 Pro",
        brand: Brand::Other,
        subtitle: "Verde aço · pílula dupla central · bordas suaves",
        frame_rgb: [64, 80, 78],
        bevel_rgb: [124, 150, 146],
        power_accent_rgb: None,
        glow_rgb: [82, 212, 178],
        outer_radius: 27,
        side_bezel: 9.5,
        top_bezel: 18.0,
        bottom_bezel: 17.5,
        portrait_aspect: None,
        camera: CameraLayout::PillIsland,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "vivo-x100-pro",
        name: "vivo X100 Pro / iQOO 12",
        brand: Brand::Other,
        subtitle: "Obsidiana cerâmica · friso bronze · furo central",
        frame_rgb: [52, 54, 62],
        bevel_rgb: [134, 118, 108],
        power_accent_rgb: Some([212, 168, 116]),
        glow_rgb: [198, 164, 128],
        outer_radius: 26,
        side_bezel: 9.5,
        top_bezel: 17.5,
        bottom_bezel: 17.5,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: "cat-rugged",
        name: "CAT S75 / Robusto Armor",
        brand: Brand::Other,
        subtitle: "Chassi blindado · cantoneiras reforçadas · tecla PTT âmbar",
        frame_rgb: [46, 50, 52],
        bevel_rgb: [96, 104, 108],
        power_accent_rgb: Some([242, 170, 52]),
        glow_rgb: [242, 182, 82],
        outer_radius: 12,
        side_bezel: 13.5,
        top_bezel: 23.0,
        bottom_bezel: 20.0,
        portrait_aspect: None,
        camera: CameraLayout::TopBezel,
        buttons: ButtonLayout::RuggedKeys,
        detail: ChassisDetail::ArmorBumpers,
    },
    PhoneDesign {
        id: "fairphone-5",
        name: "Fairphone 5",
        brand: Brand::Other,
        subtitle: "Preto reciclado modular · botões cinzelados · furo central",
        frame_rgb: [50, 56, 62],
        bevel_rgb: [98, 108, 116],
        power_accent_rgb: Some([82, 206, 154]),
        glow_rgb: [76, 206, 152],
        outer_radius: 22,
        side_bezel: 11.0,
        top_bezel: 19.0,
        bottom_bezel: 19.0,
        portrait_aspect: None,
        camera: CameraLayout::CenterPunchHole,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::None,
    },
    PhoneDesign {
        id: GENERIC_ID,
        name: "Padrão Vectra (Android)",
        brand: Brand::Other,
        subtitle: "Titânio escuro universal · compatível com Android 5.0+",
        frame_rgb: [56, 65, 80],
        bevel_rgb: [106, 120, 144],
        power_accent_rgb: None,
        glow_rgb: [72, 214, 168],
        outer_radius: 26,
        side_bezel: 11.0,
        top_bezel: 20.0,
        bottom_bezel: 17.5,
        portrait_aspect: None,
        camera: CameraLayout::TopBezel,
        buttons: ButtonLayout::Standard,
        detail: ChassisDetail::None,
    },
];

pub fn by_id(id: &str) -> &'static PhoneDesign {
    DESIGNS
        .iter()
        .find(|d| d.id == id)
        .unwrap_or_else(|| DESIGNS.last().expect("catálogo não vazio"))
}

pub fn match_device(
    model: &str,
    manufacturer: Option<&str>,
    product: Option<&str>,
) -> &'static PhoneDesign {
    let raw = format!(
        "{} {} {}",
        manufacturer.unwrap_or(""),
        model,
        product.unwrap_or("")
    );
    let spaced = normalize_spaced(&raw);
    let compact: String = spaced.chars().filter(|c| !c.is_whitespace()).collect();
    let id = match_normalized(&spaced, &compact);
    by_id(id)
}

fn normalize_spaced(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_space = true;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

fn has(spaced: &str, compact: &str, needles: &[&str]) -> bool {
    needles
        .iter()
        .any(|needle| spaced.contains(needle) || compact.contains(needle))
}

fn has_token(spaced: &str, needles: &[&str]) -> bool {
    spaced.split(' ').any(|token| needles.contains(&token))
}

fn has_samsung_tab_prefix(spaced: &str) -> bool {
    let tokens: Vec<&str> = spaced.split(' ').collect();
    let split_form = tokens.windows(2).any(|w| {
        w[0] == "sm"
            && (w[1].starts_with('t') || w[1].starts_with('x'))
            && w[1].as_bytes().get(1).is_some_and(u8::is_ascii_digit)
    });
    let compact_form = tokens.iter().any(|token| {
        (token.starts_with("smt") || token.starts_with("smx"))
            && token.as_bytes().get(3).is_some_and(u8::is_ascii_digit)
    });
    split_form || compact_form
}

fn match_normalized(spaced: &str, compact: &str) -> &'static str {
    if spaced.is_empty() {
        return GENERIC_ID;
    }

    // --- Google Pixel (nomes comerciais + codinomes) ---
    if has(spaced, compact, &["pixel 9 pro", "caiman", "komodo"]) {
        return "pixel-9-pro";
    }
    if has(spaced, compact, &["pixel 9", "tokay"]) {
        return "pixel-9";
    }
    if has(spaced, compact, &["pixel 8 pro", "husky"]) {
        return "pixel-8-pro";
    }
    if has(spaced, compact, &["pixel 8", "shiba", "akita"]) {
        return "pixel-8";
    }
    if has(
        spaced,
        compact,
        &["pixel 6", "pixel 7a", "oriole", "raven", "bluejay", "lynx"],
    ) {
        return "pixel-6";
    }
    if has(
        spaced,
        compact,
        &["pixel 7 pro", "pixel 7", "cheetah", "panther"],
    ) {
        return "pixel-7-pro";
    }
    if has(
        spaced,
        compact,
        &["pixel 5", "pixel 4a", "redfin", "bramble", "sunfish"],
    ) {
        return "pixel-5";
    }
    if spaced.contains("pixel") {
        return "pixel-8";
    }

    // --- Xiaomi / Redmi / POCO (códigos de modelo e codinomes frequentes) ---
    if has(spaced, compact, &["24030pn60", "xiaomi 14 ultra"]) || has_token(spaced, &["aurora"]) {
        return "xiaomi-14-ultra";
    }
    if has(
        spaced,
        compact,
        &["23127pn0", "23116pn5", "xiaomi 14", "houji", "shennong"],
    ) {
        return "xiaomi-14";
    }
    if has(
        spaced,
        compact,
        &[
            "2211133",
            "2210132",
            "xiaomi 13",
            "xiaomi 12",
            "fuxi",
            "nuwa",
        ],
    ) {
        return "xiaomi-13";
    }
    if has(
        spaced,
        compact,
        &[
            "23124ra7",
            "23090ra98",
            "2312crad3",
            "redmi note 13 pro",
            "garnet",
            "zircon",
        ],
    ) {
        return "redmi-note-13-pro";
    }
    if has(
        spaced,
        compact,
        &[
            "poco f6 pro",
            "23113rkc6",
            "vermeer",
            "poco f5 pro",
            "mondrian",
        ],
    ) {
        return "poco-f6-pro";
    }
    if has(
        spaced,
        compact,
        &[
            "23049pcd8",
            "24069pc21",
            "poco f5",
            "poco f6",
            "marble",
            "peridot",
        ],
    ) {
        return "poco-f5";
    }
    if has(
        spaced,
        compact,
        &[
            "2311drk48",
            "poco x6",
            "poco x5",
            "poco m6",
            "duchamp",
            "poco",
        ],
    ) {
        return "poco-x6-pro";
    }
    if has(
        spaced,
        compact,
        &["xiaomi pad", "redmi pad", "23043rp34", "nabu", "pipa"],
    ) {
        return "xiaomi-pad-6";
    }
    if has(
        spaced,
        compact,
        &["redmi 13c", "redmi 12", "redmi a3", "23106rn0da", "gale"],
    ) {
        return "redmi-13c";
    }
    if has(spaced, compact, &["redmi note", "23021raa"]) {
        return "redmi-note-12";
    }
    if has(spaced, compact, &["redmi"]) {
        return "redmi-note-12";
    }
    if has(spaced, compact, &["xiaomi"]) {
        return "xiaomi-14";
    }

    // --- Samsung (SM-* e séries Galaxy) ---
    if has(
        spaced,
        compact,
        &["sms928", "s24 ultra", "e3q", "sms938", "s25 ultra"],
    ) {
        return "galaxy-s24-ultra";
    }
    if has(
        spaced,
        compact,
        &["sms918", "s23 ultra", "dm3q", "sms908", "s22 ultra"],
    ) {
        return "galaxy-s23-ultra";
    }
    if has(
        spaced,
        compact,
        &["sms921", "sms926", "s24 plus", "galaxy s24", "e1q", "e2q"],
    ) {
        return "galaxy-s24-plus";
    }
    if has(
        spaced,
        compact,
        &["smn986", "smn985", "note 20 ultra", "note20"],
    ) {
        return "galaxy-note20-ultra";
    }
    if has(spaced, compact, &["smf9", "z fold", "galaxy fold"]) {
        return "galaxy-z-fold6";
    }
    if has(spaced, compact, &["smf7", "z flip", "galaxy flip"]) {
        return "galaxy-z-flip6";
    }
    if has(spaced, compact, &["smg97", "galaxy s10"]) {
        return "galaxy-s10";
    }
    if has_samsung_tab_prefix(spaced) || has(spaced, compact, &["galaxy tab"]) {
        return "galaxy-tab-s9";
    }
    if has(
        spaced,
        compact,
        &["sma55", "sma54", "sma53", "galaxy a55", "galaxy a54"],
    ) {
        return "galaxy-a55";
    }
    if has(
        spaced,
        compact,
        &["sma35", "sma34", "sma25", "galaxy a35", "galaxy a34"],
    ) {
        return "galaxy-a35";
    }
    if has(
        spaced,
        compact,
        &["sma15", "sma14", "sma05", "galaxy a15", "galaxy a05"],
    ) {
        return "galaxy-a15";
    }
    if has(
        spaced,
        compact,
        &["samsung", "galaxy", "sms911", "sms901", "smg99"],
    ) {
        return "galaxy-s23-fe";
    }

    // --- Motorola ---
    if has(
        spaced,
        compact,
        &["edge 50 ultra", "edge 50 pro", "xt2401", "xt2403"],
    ) {
        return "moto-edge-50-ultra";
    }
    if has(spaced, compact, &["razr", "xt2321", "xt2451"]) {
        return "moto-razr-50";
    }
    if has(spaced, compact, &["edge", "xt2301", "xt2201"]) {
        return "moto-edge-40";
    }
    if has(spaced, compact, &["moto g84", "moto g73", "bangkk"]) {
        return "moto-g84";
    }
    if has(spaced, compact, &["motorola", "moto g", "moto e", "xt23"]) {
        return "moto-g54";
    }

    // --- OnePlus / OPPO / Realme ---
    if has(
        spaced,
        compact,
        &["oneplus 12", "cph2581", "cph2573", "cph2609", "pjd110"],
    ) {
        return "oneplus-12";
    }
    if has(
        spaced,
        compact,
        &["oneplus 10", "oneplus 9", "ne221", "le212"],
    ) {
        return "oneplus-10-pro";
    }
    if has(spaced, compact, &["oneplus", "nord", "cph2449", "cph2493"]) {
        return "oneplus-11";
    }
    if has(spaced, compact, &["find x", "reno", "oppo find", "phz110"]) {
        return "oppo-find-x7";
    }
    if has(spaced, compact, &["oppo"]) {
        return "oppo-a79";
    }
    if has(spaced, compact, &["realme", "rmx"]) {
        return "realme-gt6";
    }

    // --- ASUS / Nothing / Sony / HONOR / vivo / Robustos / Fairphone ---
    if has(
        spaced,
        compact,
        &["rog phone", "ai2401", "ai2205", "asus i00"],
    ) {
        return "rog-phone-8";
    }
    if has(spaced, compact, &["zenfone", "ai2302", "ai2202", "asus"]) {
        return "zenfone-10";
    }
    if has(spaced, compact, &["phone 2a", "a142", "pacman"]) {
        return "nothing-phone-2a";
    }
    if has(spaced, compact, &["nothing", "a065", "a063"]) {
        return "nothing-phone-2";
    }
    if has(spaced, compact, &["xperia", "xqdq", "xqec", "xqct", "sony"]) {
        return "xperia-1-vi";
    }
    if has(spaced, compact, &["honor", "bvlan", "pgt", "elpan"]) {
        return "honor-magic6";
    }
    if has(spaced, compact, &["vivo", "iqoo", "v2324", "v2309"]) {
        return "vivo-x100-pro";
    }
    if has(
        spaced,
        compact,
        &["cat s", "ulefone", "armor", "doogee", "blackview", "rugged"],
    ) {
        return "cat-rugged";
    }
    if has(spaced, compact, &["fairphone", "fp5", "fp4"]) {
        return "fairphone-5";
    }

    GENERIC_ID
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalog_has_dozens_of_unique_safe_designs() {
        assert!(
            DESIGNS.len() >= 48,
            "esperadas dezenas de designs distintos, encontradas {}",
            DESIGNS.len()
        );
        let mut ids = HashSet::new();
        for design in DESIGNS {
            assert!(ids.insert(design.id), "ID duplicado: {}", design.id);
            assert!(
                design.side_bezel >= 8.0 && design.side_bezel <= 14.0,
                "Moldura lateral fora do intervalo seguro em {}",
                design.id
            );
            assert!(
                design.top_bezel + design.bottom_bezel <= 46.0,
                "Soma de moldura vertical fora do intervalo seguro em {}",
                design.id
            );
        }
    }

    #[test]
    fn matches_popular_android_models_and_codenames() {
        assert_eq!(match_device("Pixel 9 Pro", None, None).id, "pixel-9-pro");
        assert_eq!(
            match_device("Pixel 7", Some("Google"), Some("panther")).id,
            "pixel-7-pro"
        );
        assert_eq!(
            match_device("Pixel 7a", Some("Google"), Some("lynx")).id,
            "pixel-6"
        );
        assert_eq!(
            match_device("SM-X710", Some("samsung"), None).id,
            "galaxy-tab-s9"
        );
        assert_eq!(
            match_device("AuroraPhone X1", Some("Other"), None).id,
            GENERIC_ID
        );
        assert_eq!(
            match_device("SmartTest SMT-pro", Some("Other"), None).id,
            GENERIC_ID
        );
        assert_eq!(
            match_device("SM-S928B", Some("samsung"), Some("e3qxxx")).id,
            "galaxy-s24-ultra"
        );
        assert_eq!(
            match_device("SM-A556E", Some("samsung"), None).id,
            "galaxy-a55"
        );
        assert_eq!(
            match_device("23124RA7EO", Some("Xiaomi"), None).id,
            "redmi-note-13-pro"
        );
        assert_eq!(
            match_device("23049PCD8G", Some("Xiaomi"), Some("marble")).id,
            "poco-f5"
        );
        assert_eq!(
            match_device("moto g84 5G", Some("motorola"), None).id,
            "moto-g84"
        );
        assert_eq!(
            match_device("CPH2581", Some("OnePlus"), None).id,
            "oneplus-12"
        );
        assert_eq!(
            match_device("ASUS_AI2401_A", Some("asus"), None).id,
            "rog-phone-8"
        );
        assert_eq!(
            match_device("A065", Some("Nothing"), None).id,
            "nothing-phone-2"
        );
        assert_eq!(
            match_device("XQ-DQ72", Some("Sony"), None).id,
            "xperia-1-vi"
        );
        assert_eq!(match_device("Desconhecido XYZ", None, None).id, GENERIC_ID);
    }
}
