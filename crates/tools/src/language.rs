//! Language codes as media files keep them: a page says `pt-BR` or `tr`, an MP4 or MKV track
//! takes ISO 639-2's three letters (ffmpeg leaves an MP4's track "und" for anything else).

/// ISO 639-1's two letters and ISO 639-2's three (the terminology code, `deu`, which MP4 wants;
/// ffmpeg writes MKV's `ger` from it).
#[rustfmt::skip]
const THREE: &[(&str, &str)] = &[
    ("aa", "aar"), ("ab", "abk"), ("ae", "ave"), ("af", "afr"), ("ak", "aka"), ("am", "amh"),
    ("an", "arg"), ("ar", "ara"), ("as", "asm"), ("av", "ava"), ("ay", "aym"), ("az", "aze"),
    ("ba", "bak"), ("be", "bel"), ("bg", "bul"), ("bi", "bis"), ("bm", "bam"), ("bn", "ben"),
    ("bo", "bod"), ("br", "bre"), ("bs", "bos"), ("ca", "cat"), ("ce", "che"), ("ch", "cha"),
    ("co", "cos"), ("cr", "cre"), ("cs", "ces"), ("cu", "chu"), ("cv", "chv"), ("cy", "cym"),
    ("da", "dan"), ("de", "deu"), ("dv", "div"), ("dz", "dzo"), ("ee", "ewe"), ("el", "ell"),
    ("en", "eng"), ("eo", "epo"), ("es", "spa"), ("et", "est"), ("eu", "eus"), ("fa", "fas"),
    ("ff", "ful"), ("fi", "fin"), ("fj", "fij"), ("fo", "fao"), ("fr", "fra"), ("fy", "fry"),
    ("ga", "gle"), ("gd", "gla"), ("gl", "glg"), ("gn", "grn"), ("gu", "guj"), ("gv", "glv"),
    ("ha", "hau"), ("he", "heb"), ("hi", "hin"), ("ho", "hmo"), ("hr", "hrv"), ("ht", "hat"),
    ("hu", "hun"), ("hy", "hye"), ("hz", "her"), ("ia", "ina"), ("id", "ind"), ("ie", "ile"),
    ("ig", "ibo"), ("ii", "iii"), ("ik", "ipk"), ("io", "ido"), ("is", "isl"), ("it", "ita"),
    ("iu", "iku"), ("ja", "jpn"), ("jv", "jav"), ("ka", "kat"), ("kg", "kon"), ("ki", "kik"),
    ("kj", "kua"), ("kk", "kaz"), ("kl", "kal"), ("km", "khm"), ("kn", "kan"), ("ko", "kor"),
    ("kr", "kau"), ("ks", "kas"), ("ku", "kur"), ("kv", "kom"), ("kw", "cor"), ("ky", "kir"),
    ("la", "lat"), ("lb", "ltz"), ("lg", "lug"), ("li", "lim"), ("ln", "lin"), ("lo", "lao"),
    ("lt", "lit"), ("lu", "lub"), ("lv", "lav"), ("mg", "mlg"), ("mh", "mah"), ("mi", "mri"),
    ("mk", "mkd"), ("ml", "mal"), ("mn", "mon"), ("mr", "mar"), ("ms", "msa"), ("mt", "mlt"),
    ("my", "mya"), ("na", "nau"), ("nb", "nob"), ("nd", "nde"), ("ne", "nep"), ("ng", "ndo"),
    ("nl", "nld"), ("nn", "nno"), ("no", "nor"), ("nr", "nbl"), ("nv", "nav"), ("ny", "nya"),
    ("oc", "oci"), ("oj", "oji"), ("om", "orm"), ("or", "ori"), ("os", "oss"), ("pa", "pan"),
    ("pi", "pli"), ("pl", "pol"), ("ps", "pus"), ("pt", "por"), ("qu", "que"), ("rm", "roh"),
    ("rn", "run"), ("ro", "ron"), ("ru", "rus"), ("rw", "kin"), ("sa", "san"), ("sc", "srd"),
    ("sd", "snd"), ("se", "sme"), ("sg", "sag"), ("si", "sin"), ("sk", "slk"), ("sl", "slv"),
    ("sm", "smo"), ("sn", "sna"), ("so", "som"), ("sq", "sqi"), ("sr", "srp"), ("ss", "ssw"),
    ("st", "sot"), ("su", "sun"), ("sv", "swe"), ("sw", "swa"), ("ta", "tam"), ("te", "tel"),
    ("tg", "tgk"), ("th", "tha"), ("ti", "tir"), ("tk", "tuk"), ("tl", "tgl"), ("tn", "tsn"),
    ("to", "ton"), ("tr", "tur"), ("ts", "tso"), ("tt", "tat"), ("tw", "twi"), ("ty", "tah"),
    ("ug", "uig"), ("uk", "ukr"), ("ur", "urd"), ("uz", "uzb"), ("ve", "ven"), ("vi", "vie"),
    ("vo", "vol"), ("wa", "wln"), ("wo", "wol"), ("xh", "xho"), ("yi", "yid"), ("yo", "yor"),
    ("za", "zha"), ("zh", "zho"), ("zu", "zul"),
];

/// Two-letter codes replaced long ago that sites still send (YouTube's Hebrew is `iw`).
const OLD: &[(&str, &str)] = &[("in", "ind"), ("iw", "heb"), ("ji", "yid"), ("jw", "jav")];

/// The code a media file's track gets for the language `code`: its first part (`pt` of `pt-BR`,
/// `zh` of `zh-Hans`; a track has no room for a region or a script) in three letters. One no
/// table knows stays as written.
pub fn track_language(code: &str) -> String {
    let whole = code.trim().to_ascii_lowercase();
    let first = whole.split(['-', '_']).next().unwrap_or_default();
    if first.len() == 3 && first.bytes().all(|b| b.is_ascii_lowercase()) {
        return first.to_owned();
    }
    THREE
        .iter()
        .chain(OLD)
        .find(|(two, _)| *two == first)
        .map_or_else(|| whole.clone(), |(_, three)| (*three).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tracks_language_is_three_letters() {
        for (code, three) in [
            ("tr", "tur"),
            ("de", "deu"),
            ("eng", "eng"),
            // A region or a script goes: an MP4 lost the whole language for it.
            ("pt-BR", "por"),
            ("zh-Hans", "zho"),
            ("zh_TW", "zho"),
            ("es-419", "spa"),
            ("en-orig", "eng"),
            ("fil-PH", "fil"),
            (" EN ", "eng"),
            ("iw", "heb"),
            ("ca", "cat"),
            ("sw", "swa"),
            // Unknown: as written.
            ("xx-yy", "xx-yy"),
            ("", ""),
        ] {
            assert_eq!(track_language(code), three, "{code}");
        }
    }

    /// Every code of the table, alone and with a region, comes out as three letters; none is
    /// there twice.
    #[test]
    fn every_two_letter_code_has_its_three() {
        let mut seen = std::collections::HashSet::new();
        for (two, three) in THREE.iter().chain(OLD) {
            assert!(seen.insert(two), "{two} twice");
            assert!(three.len() == 3 && two.len() == 2, "{two} {three}");
            assert_eq!(track_language(two), *three);
            assert_eq!(track_language(&format!("{two}-XX")), *three);
        }
        assert_eq!(THREE.len(), 183);
    }
}
