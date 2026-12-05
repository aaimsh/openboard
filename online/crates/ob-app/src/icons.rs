//! Project icons and the app's few drawings. A project's icon is stored as the Mac app stores it:
//! nothing, one emoji, or an SF Symbols name (`hammer.fill`). SF Symbols can't ship outside Apple's
//! systems, so the app draws each of the Mac picker's names, and the outline names it used before
//! (with or without `.fill`), with a Lucide icon (ISC license, bundled by gpui-kit-assets). A name
//! with no drawing shows the project key's first letter.
use std::borrow::Cow;
use std::sync::OnceLock;

use gpui_kit::{AssetSource, SharedString};

gpui_kit::assets::icon_assets!(
    Lucide,
    [
        // The picker's icons.
        Star,
        Bookmark,
        Heart,
        Flag,
        Zap,
        Triangle,
        Asterisk,
        Bell,
        Lightbulb,
        Shapes,
        LayoutGrid,
        Grip,
        Layers,
        Database,
        Inbox,
        Copy,
        Folder,
        Archive,
        Calendar,
        Mail,
        SquareCheck,
        File,
        FileText,
        Book,
        MessageCircleMore,
        Users,
        SquareTerminal,
        Wrench,
        Square,
        Ellipse,
        Circle,
        Moon,
        Sun,
        Earth,
        Leaf,
        Cloud,
        PawPrint,
        ShoppingBasket,
        Gift,
        BedDouble,
        Utensils,
        Dumbbell,
        Plane,
        Music,
        Palette,
        Video,
        Bandage,
        Code,
        Volleyball,
        House,
        Briefcase,
        ShoppingCart,
        Camera,
        Gamepad2,
        GraduationCap,
        Sparkles,
        ChartColumn,
        Paintbrush,
        Building2,
        Car,
        PersonStanding,
        Brain,
        Flame,
        Tag,
        Key,
        Lock,
        MapPin,
        Coffee,
        Scissors,
        WandSparkles,
        Puzzle,
        Trophy,
        Target,
        Hammer,
        Globe,
        Laptop,
        Smartphone,
        Headphones,
        Film,
        Image,
        Newspaper,
        BriefcaseMedical,
        Stethoscope,
        Pill,
        CircleDollarSign,
        CreditCard,
        Banknote,
        ChartPie,
        Link,
        Server,
        Cpu,
        RadioTower,
        Network,
        Shield,
        Eye,
        Hand,
        Atom,
        FlaskConical,
        TreeDeciduous,
        MountainSnow,
        Snowflake,
        Droplet,
        Bike,
        Sailboat,
        TramFront,
        Package,
        ClipboardList,
        Pencil,
        NotepadText,
        MessagesSquare,
        Phone,
        FaceSlightlySmiling,
        // The app's own: the theme editor, the icon picker, the Overview, pins.
        MoonStar,
        Plus,
        Minus,
        ChevronLeft,
        ChevronRight,
        Trash,
        Search,
        X,
        Medal,
        Contrast,
        CircleAlert,
        CircleCheck,
        Pin,
        PinOff,
        Settings,
    ]
);

/// The app's assets: the icons above, then the kit's own.
#[derive(Clone, Copy, Debug, Default)]
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> gpui_kit::Result<Option<Cow<'static, [u8]>>> {
        match Lucide.load(path)? {
            Some(bytes) => Ok(Some(bytes)),
            None => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> gpui_kit::Result<Vec<SharedString>> {
        let mut out = Lucide.list(path)?;
        out.extend(gpui_kit::assets::Assets.list(path)?);
        out.sort();
        out.dedup();
        Ok(out)
    }
}

/// The Mac app's picker icons, in its order (`ProjectIcons.all`).
pub const PICKER: [&str; 111] = [
    "star.fill",
    "bookmark.fill",
    "heart.fill",
    "flag.fill",
    "bolt.fill",
    "triangle.fill",
    "asterisk",
    "bell.fill",
    "lightbulb.fill",
    "square.on.circle.fill",
    "square.grid.2x2.fill",
    "circle.grid.3x3.fill",
    "square.stack.3d.up.fill",
    "cylinder.split.1x2.fill",
    "tray.fill",
    "square.on.square.fill",
    "folder.fill",
    "tray.full.fill",
    "calendar",
    "envelope.fill",
    "checkmark.square.fill",
    "doc.fill",
    "book.fill",
    "ellipsis.bubble.fill",
    "person.2.fill",
    "apple.terminal.fill",
    "wrench.and.screwdriver.fill",
    "square.fill",
    "oval.fill",
    "circle.fill",
    "moon.fill",
    "sun.max.fill",
    "globe.americas.fill",
    "leaf.fill",
    "cloud.fill",
    "pawprint.fill",
    "basket.fill",
    "gift.fill",
    "bed.double.fill",
    "fork.knife",
    "dumbbell.fill",
    "airplane",
    "music.note",
    "paintpalette.fill",
    "video.fill",
    "bandage.fill",
    "chevron.left.forwardslash.chevron.right",
    "baseball.fill",
    "house.fill",
    "briefcase.fill",
    "cart.fill",
    "camera.fill",
    "gamecontroller.fill",
    "graduationcap.fill",
    "sparkles",
    "chart.bar.fill",
    "paintbrush.fill",
    "building.2.fill",
    "car.fill",
    "figure.run",
    "brain.head.profile",
    "flame.fill",
    "tag.fill",
    "key.fill",
    "lock.fill",
    "mappin",
    "cup.and.saucer.fill",
    "scissors",
    "wand.and.stars",
    "puzzlepiece.fill",
    "trophy.fill",
    "target",
    "hammer.fill",
    "globe",
    "laptopcomputer",
    "iphone",
    "headphones",
    "film.fill",
    "photo.fill",
    "newspaper.fill",
    "cross.case.fill",
    "stethoscope",
    "pills.fill",
    "dollarsign.circle.fill",
    "creditcard.fill",
    "banknote.fill",
    "chart.pie.fill",
    "link",
    "server.rack",
    "cpu.fill",
    "antenna.radiowaves.left.and.right",
    "network",
    "shield.fill",
    "eye.fill",
    "hand.raised.fill",
    "atom",
    "flask.fill",
    "tree.fill",
    "mountain.2.fill",
    "snowflake",
    "drop.fill",
    "bicycle",
    "sailboat.fill",
    "tram.fill",
    "shippingbox.fill",
    "list.bullet.clipboard.fill",
    "pencil",
    "note.text",
    "bubble.left.and.bubble.right.fill",
    "phone.fill",
    "face.smiling.inverse",
];

/// Each SF Symbols name without `.fill`, and the Lucide icon that draws it.
const DRAWINGS: [(&str, &str); 112] = [
    ("star", "icons/star.svg"),
    ("bookmark", "icons/bookmark.svg"),
    ("heart", "icons/heart.svg"),
    ("flag", "icons/flag.svg"),
    ("bolt", "icons/zap.svg"),
    ("triangle", "icons/triangle.svg"),
    ("asterisk", "icons/asterisk.svg"),
    ("bell", "icons/bell.svg"),
    ("lightbulb", "icons/lightbulb.svg"),
    ("square.on.circle", "icons/shapes.svg"),
    ("square.grid.2x2", "icons/layout-grid.svg"),
    ("circle.grid.3x3", "icons/grip.svg"),
    ("square.stack.3d.up", "icons/layers.svg"),
    ("cylinder.split.1x2", "icons/database.svg"),
    ("tray", "icons/inbox.svg"),
    ("square.on.square", "icons/copy.svg"),
    ("folder", "icons/folder.svg"),
    ("tray.full", "icons/archive.svg"),
    ("calendar", "icons/calendar.svg"),
    ("envelope", "icons/mail.svg"),
    ("checkmark.square", "icons/square-check.svg"),
    ("doc", "icons/file.svg"),
    ("doc.text", "icons/file-text.svg"),
    ("book", "icons/book.svg"),
    ("ellipsis.bubble", "icons/message-circle-more.svg"),
    ("person.2", "icons/users.svg"),
    ("apple.terminal", "icons/square-terminal.svg"),
    ("wrench.and.screwdriver", "icons/wrench.svg"),
    ("square", "icons/square.svg"),
    ("oval", "icons/ellipse.svg"),
    ("circle", "icons/circle.svg"),
    ("moon", "icons/moon.svg"),
    ("sun.max", "icons/sun.svg"),
    ("globe.americas", "icons/earth.svg"),
    ("leaf", "icons/leaf.svg"),
    ("cloud", "icons/cloud.svg"),
    ("pawprint", "icons/paw-print.svg"),
    ("basket", "icons/shopping-basket.svg"),
    ("gift", "icons/gift.svg"),
    ("bed.double", "icons/bed-double.svg"),
    ("fork.knife", "icons/utensils.svg"),
    ("dumbbell", "icons/dumbbell.svg"),
    ("airplane", "icons/plane.svg"),
    ("music.note", "icons/music.svg"),
    ("paintpalette", "icons/palette.svg"),
    ("video", "icons/video.svg"),
    ("bandage", "icons/bandage.svg"),
    ("chevron.left.forwardslash.chevron.right", "icons/code.svg"),
    ("baseball", "icons/volleyball.svg"),
    ("house", "icons/house.svg"),
    ("briefcase", "icons/briefcase.svg"),
    ("cart", "icons/shopping-cart.svg"),
    ("camera", "icons/camera.svg"),
    ("gamecontroller", "icons/gamepad-2.svg"),
    ("graduationcap", "icons/graduation-cap.svg"),
    ("sparkles", "icons/sparkles.svg"),
    ("chart.bar", "icons/chart-column.svg"),
    ("paintbrush", "icons/paintbrush.svg"),
    ("building.2", "icons/building-2.svg"),
    ("car", "icons/car.svg"),
    ("figure.run", "icons/person-standing.svg"),
    ("brain.head.profile", "icons/brain.svg"),
    ("flame", "icons/flame.svg"),
    ("tag", "icons/tag.svg"),
    ("key", "icons/key.svg"),
    ("lock", "icons/lock.svg"),
    ("mappin", "icons/map-pin.svg"),
    ("cup.and.saucer", "icons/coffee.svg"),
    ("scissors", "icons/scissors.svg"),
    ("wand.and.stars", "icons/wand-sparkles.svg"),
    ("puzzlepiece", "icons/puzzle.svg"),
    ("trophy", "icons/trophy.svg"),
    ("target", "icons/target.svg"),
    ("hammer", "icons/hammer.svg"),
    ("globe", "icons/globe.svg"),
    ("laptopcomputer", "icons/laptop.svg"),
    ("iphone", "icons/smartphone.svg"),
    ("headphones", "icons/headphones.svg"),
    ("film", "icons/film.svg"),
    ("photo", "icons/image.svg"),
    ("newspaper", "icons/newspaper.svg"),
    ("cross.case", "icons/briefcase-medical.svg"),
    ("stethoscope", "icons/stethoscope.svg"),
    ("pills", "icons/pill.svg"),
    ("dollarsign.circle", "icons/circle-dollar-sign.svg"),
    ("creditcard", "icons/credit-card.svg"),
    ("banknote", "icons/banknote.svg"),
    ("chart.pie", "icons/chart-pie.svg"),
    ("link", "icons/link.svg"),
    ("server.rack", "icons/server.svg"),
    ("cpu", "icons/cpu.svg"),
    ("antenna.radiowaves.left.and.right", "icons/radio-tower.svg"),
    ("network", "icons/network.svg"),
    ("shield", "icons/shield.svg"),
    ("eye", "icons/eye.svg"),
    ("hand.raised", "icons/hand.svg"),
    ("atom", "icons/atom.svg"),
    ("flask", "icons/flask-conical.svg"),
    ("tree", "icons/tree-deciduous.svg"),
    ("mountain.2", "icons/mountain-snow.svg"),
    ("snowflake", "icons/snowflake.svg"),
    ("drop", "icons/droplet.svg"),
    ("bicycle", "icons/bike.svg"),
    ("sailboat", "icons/sailboat.svg"),
    ("tram", "icons/tram-front.svg"),
    ("shippingbox", "icons/package.svg"),
    ("list.bullet.clipboard", "icons/clipboard-list.svg"),
    ("pencil", "icons/pencil.svg"),
    ("note.text", "icons/notepad-text.svg"),
    ("bubble.left.and.bubble.right", "icons/messages-square.svg"),
    ("phone", "icons/phone.svg"),
    ("face.smiling.inverse", "icons/face-slightly-smiling.svg"),
];

/// The app's own drawings.
pub mod ui {
    pub const AUTO: &str = "icons/sparkles.svg";
    pub const LIGHT: &str = "icons/sun.svg";
    pub const DARK: &str = "icons/moon-star.svg";
    pub const PLUS: &str = "icons/plus.svg";
    pub const MINUS: &str = "icons/minus.svg";
    pub const PREVIOUS: &str = "icons/chevron-left.svg";
    pub const NEXT: &str = "icons/chevron-right.svg";
    pub const TRASH: &str = "icons/trash.svg";
    pub const SEARCH: &str = "icons/search.svg";
    pub const CLOSE: &str = "icons/x.svg";
    pub const OPEN: &str = "icons/circle.svg";
    pub const IN_PROGRESS: &str = "icons/contrast.svg";
    pub const OVERDUE: &str = "icons/circle-alert.svg";
    pub const DONE: &str = "icons/circle-check.svg";
    pub const CALENDAR: &str = "icons/calendar.svg";
    pub const PROGRESS: &str = "icons/chart-column.svg";
    pub const LABELS: &str = "icons/tag.svg";
    pub const MODULES: &str = "icons/package.svg";
    pub const LANES: &str = "icons/layout-grid.svg";
    pub const PEOPLE: &str = "icons/users.svg";
    pub const PIN: &str = "icons/pin.svg";
    pub const UNPIN: &str = "icons/pin-off.svg";
    pub const SETTINGS: &str = "icons/settings.svg";
}

/// The Lucide drawing of an SF Symbols name, with or without `.fill`.
pub fn drawing(symbol: &str) -> Option<&'static str> {
    let base = symbol.strip_suffix(".fill").unwrap_or(symbol);
    DRAWINGS.iter().find(|(name, _)| *name == base).map(|(_, path)| *path)
}

/// How a project's icon shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Glyph {
    /// No icon: a dot, like the Mac app's projects without one.
    Dot,
    Emoji(String),
    /// A Lucide drawing, by its asset path.
    Icon(&'static str),
    /// A symbol name with no drawing here: the key's first letter.
    Letter(String),
}

pub fn glyph(icon: &str, key: &str) -> Glyph {
    let icon = icon.trim();
    if icon.is_empty() {
        Glyph::Dot
    } else if ob_shared::rules::icon::is_emoji(icon) {
        Glyph::Emoji(icon.to_string())
    } else if let Some(path) = drawing(icon) {
        Glyph::Icon(path)
    } else {
        Glyph::Letter(key.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default())
    }
}

/// A group of emoji in the picker, as the Mac app's: its name and the icon of its button.
pub struct EmojiCategory {
    pub id: &'static str,
    pub name: &'static str,
    pub icon: &'static str,
}

pub const EMOJI_CATEGORIES: [EmojiCategory; 8] = [
    EmojiCategory { id: "smileys", name: "Smileys & People", icon: "icons/face-slightly-smiling.svg" },
    EmojiCategory { id: "nature", name: "Animals & Nature", icon: "icons/sun.svg" },
    EmojiCategory { id: "food", name: "Food & Drink", icon: "icons/coffee.svg" },
    EmojiCategory { id: "activity", name: "Activity", icon: "icons/medal.svg" },
    EmojiCategory { id: "travel", name: "Travel & Places", icon: "icons/car.svg" },
    EmojiCategory { id: "objects", name: "Objects", icon: "icons/gift.svg" },
    EmojiCategory { id: "symbols", name: "Symbols", icon: "icons/heart.svg" },
    EmojiCategory { id: "flags", name: "Flags", icon: "icons/flag.svg" },
];

/// One emoji of the picker: the emoji, its lowercased name, its category (an index into
/// [`EMOJI_CATEGORIES`]).
pub struct EmojiEntry {
    pub emoji: &'static str,
    pub name: String,
    pub category: usize,
}

fn category_of(group: emojis::Group) -> usize {
    use emojis::Group::*;
    match group {
        SmileysAndEmotion | PeopleAndBody => 0,
        AnimalsAndNature => 1,
        FoodAndDrink => 2,
        Activities => 3,
        TravelAndPlaces => 4,
        Objects => 5,
        Symbols => 6,
        Flags => 7,
    }
}

/// Whether the picker offers this emoji: like the Mac app's, one character that is drawn as an
/// emoji, or a country's flag; and from Unicode 12 or before, so every computer's emoji font has it.
fn offered(e: &emojis::Emoji) -> bool {
    let s = e.as_str();
    let mut chars = s.chars();
    let (Some(first), second, third) = (chars.next(), chars.next(), chars.next()) else { return false };
    let regional = |c: char| ('\u{1F1E6}'..='\u{1F1FF}').contains(&c);
    let shape_ok = match (second, third) {
        (None, _) => true,
        (Some(second), None) => regional(first) && regional(second),
        _ => false,
    };
    shape_ok && e.unicode_version() <= emojis::UnicodeVersion::new(12, 0)
}

/// Every emoji the picker offers, category by category.
pub fn emoji() -> &'static [EmojiEntry] {
    static ALL: OnceLock<Vec<EmojiEntry>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut all: Vec<EmojiEntry> = emojis::iter()
            .filter(|e| offered(e))
            .map(|e| EmojiEntry { emoji: e.as_str(), name: e.name().to_lowercase(), category: category_of(e.group()) })
            .collect();
        all.sort_by_key(|e| e.category);
        all
    })
}

/// The emoji whose name has every word typed, in the picker's order.
pub fn search_emoji(query: &str) -> Vec<&'static EmojiEntry> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    emoji().iter().filter(|e| words.iter().all(|w| e.name.contains(w.as_str()))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picker_icon_and_the_old_outline_names_have_a_drawing_the_app_carries() {
        for name in PICKER {
            let path = drawing(name).unwrap_or_else(|| panic!("{name} has no drawing"));
            assert!(AppAssets.load(path).unwrap().is_some(), "{path} is bundled");
        }
        // The names the Mac app used before its filled ones, as the sample file has them.
        for (name, path) in [
            ("hammer", "icons/hammer.svg"),
            ("globe", "icons/globe.svg"),
            ("house", "icons/house.svg"),
            ("graduationcap", "icons/graduation-cap.svg"),
            ("doc.text", "icons/file-text.svg"),
            ("folder", "icons/folder.svg"),
        ] {
            assert_eq!(drawing(name), Some(path), "{name}");
        }
        for path in [
            ui::AUTO,
            ui::DARK,
            ui::PLUS,
            ui::TRASH,
            ui::SEARCH,
            ui::PIN,
            ui::UNPIN,
            ui::OVERDUE,
            ui::IN_PROGRESS,
            ui::SETTINGS,
        ] {
            assert!(AppAssets.load(path).unwrap().is_some(), "{path} is bundled");
        }
        for c in &EMOJI_CATEGORIES {
            assert!(AppAssets.load(c.icon).unwrap().is_some(), "{} is bundled", c.icon);
        }
        // The kit's own icons still load.
        assert!(AppAssets.load("icons/check.svg").unwrap().is_some());
    }

    #[test]
    fn an_icon_shows_as_a_dot_an_emoji_a_drawing_or_the_keys_first_letter() {
        assert_eq!(glyph("", "WEB"), Glyph::Dot);
        assert_eq!(glyph("🚀", "WEB"), Glyph::Emoji("🚀".into()));
        assert_eq!(glyph("hammer.fill", "WEB"), Glyph::Icon("icons/hammer.svg"));
        assert_eq!(glyph("hammer", "WEB"), Glyph::Icon("icons/hammer.svg"));
        assert_eq!(glyph("airplane.circle", "web"), Glyph::Letter("W".into()), "no drawing: the key's letter");
    }

    #[test]
    fn the_emoji_picker_has_the_mac_apps_categories_in_order_and_finds_emoji_by_name() {
        let all = emoji();
        assert!(all.len() > 1000, "{} emoji", all.len());
        assert!(all.windows(2).all(|w| w[0].category <= w[1].category), "category by category");
        assert_eq!(all[0].emoji, "😀", "smileys first");
        for (c, category) in EMOJI_CATEGORIES.iter().enumerate() {
            assert!(all.iter().any(|e| e.category == c), "{} has emoji", category.name);
        }
        // One character, or a flag; nothing newer than Unicode 12 (🥲 is 13).
        assert!(all.iter().any(|e| e.emoji == "🇯🇵"));
        assert!(all.iter().all(|e| e.emoji != "🥲" && e.emoji != "👨‍👩‍👧"));
        let found: Vec<&str> = search_emoji("rocket").iter().map(|e| e.emoji).collect();
        assert_eq!(found, ["🚀"]);
        assert!(search_emoji("japan flag").iter().any(|e| e.emoji == "🇯🇵"));
        assert!(search_emoji("  ").len() == all.len(), "nothing typed: every emoji");
    }
}
