/// Bombchus are not listed: a Bombchu pack at a pickup spot is a built pack that plays its get
/// event every time, so the Bombchu Bag question (crate::bombchu_bag::guard) is always asked.
pub const PICKUPS: [(&str, &str); 30] = [
    ("Rupee (1)", "Obj_Rupee_Green"),
    ("Rupees (5)", "Obj_Rupee_Blue"),
    ("Rupees (20)", "Obj_Rupee_Red"),
    ("Rupees (50)", "Obj_Rupee_Purple"),
    ("Rupees (200)", "Obj_Rupee_Gold"),
    ("Recovery Heart", "Obj_Heart"),
    ("Fairy Drop", "Obj_Fairy"),
    ("Deku Nuts (5)", "Obj_DekuNut"),
    ("Deku Nuts (10)", "Obj_DekuNut"),
    ("Deku Stick (1)", "Obj_DekuStick"),
    ("Deku Seeds (30)", "Obj_DekuSeed"),
    ("Bomb (1)", "Obj_Bomb"),
    ("Bombs (5)", "Obj_Bomb"),
    ("Bombs (10)", "Obj_Bomb"),
    ("Bombs (20)", "Obj_Bomb"),
    ("Arrows (5)", "Obj_ArrowBundle_Small"),
    ("Arrows (10)", "Obj_ArrowBundle_Medium"),
    ("Arrows (30)", "Obj_ArrowBundle_Large"),
    ("Fire Arrows", "Obj_Arrow_Fire"),
    ("Goron Tunic", "Obj_Armor_Goron"),
    ("Zora Tunic", "Obj_Armor_Zora"),
    ("Deku Shield", "Obj_Shield_Deku"),
    ("Hylian Shield", "Obj_Shield_Hylian"),
    ("Heart Container", "Obj_Heart_Container"),
    ("Piece of Heart", "Obj_Heart_Piece"),
    ("Piece of Heart (Out of Logic)", "Obj_Heart_Piece"),
    ("Piece of Heart (Treasure Chest Game)", "Obj_Heart_Piece"),
    ("Gold Skulltula Token", "Obj_Token_Gold"),
    ("Business Scrub Seed", "Obj_ScrubBusinessSeed"),
    ("Magic Jar (Large)", "Obj_MagicJar_Large"),
];

pub const TOKEN: &str = "Obj_Token_Gold";
const REFILLS: [&str; 7] = ["Obj_Rupee_", "Obj_Fairy", "Obj_DekuNut", "Obj_DekuStick", "Obj_DekuSeed", "Obj_Bomb", "Obj_ArrowBundle_"];

pub fn of(item: &str) -> Option<&'static str> {
    PICKUPS.iter().find(|(n, _)| *n == item).map(|(_, a)| *a)
}

pub fn refill(actor: &str) -> bool {
    actor == "Obj_Heart" || REFILLS.iter().any(|r| actor.starts_with(r))
}

pub fn holds(item: &str) -> bool {
    of(item).is_none_or(|a| !refill(a))
}

pub fn shipped_kit(item: &str) -> Option<&'static str> {
    of(item).filter(|a| !refill(a) && *a != TOKEN)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slice::data::Data;

    #[test]
    fn every_pickup_item_is_a_real_item_and_none_is_progressive_or_dungeon_scoped() {
        let d: Data = Data::load().unwrap();
        for (n, a) in PICKUPS {
            let i = d.item(n).unwrap_or_else(|| panic!("{n} is not an item"));
            assert!(a.starts_with("Obj_"), "{n} maps to {a}");
            assert!(i.tiers.is_empty(), "{n}");
            assert!(i.dungeon.is_none(), "{n}");
            assert!(!matches!(i.kind.as_str(), "SmallKey" | "BossKey" | "Map" | "Compass" | "SilverRupee"), "{n}");
        }
    }

    #[test]
    fn refills_need_no_kit_and_everything_else_does() {
        assert!(!holds("Rupees (20)") && !holds("Recovery Heart") && !holds("Bombs (5)") && !holds("Arrows (30)") && !holds("Deku Seeds (30)"));
        assert!(holds("Hookshot") && holds("Fire Arrows") && holds("Goron Tunic") && holds("Heart Container") && holds("Gold Skulltula Token"));
        assert_eq!(shipped_kit("Fire Arrows"), Some("Obj_Arrow_Fire"));
        assert_eq!(shipped_kit("Gold Skulltula Token"), None);
        assert_eq!(shipped_kit("Rupees (5)"), None);
        assert_eq!(shipped_kit("Hookshot"), None);
    }

    #[test]
    fn unlisted_items_have_no_pickup() {
        assert_eq!(of("Hookshot"), None);
        assert_eq!(of("Nothing"), None);
        assert_eq!(of("Piece of Heart (Treasure Chest Game)"), Some("Obj_Heart_Piece"));
        assert_eq!(shipped_kit("Piece of Heart"), Some("Obj_Heart_Piece"));
        assert_eq!(of("Ocarina"), None);
        assert_eq!(of("Fire Arrows"), Some("Obj_Arrow_Fire"));
    }
}
