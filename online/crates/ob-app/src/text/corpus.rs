//! The fixed Arabic corpus the M0 gate is judged on. Shared by the tests and the lab app.

/// A corpus line, the direction its paragraph must take, and what it exercises.
pub struct Sample {
    pub name: &'static str,
    pub text: &'static str,
    pub rtl: bool,
}

pub const PURE_ARABIC: &str = "تصميم الصفحة الرئيسية";
pub const TASHKEEL: &str = "مُحَمَّدٌ يَكْتُبُ الدَّرْسَ";
pub const LAM_ALEF: &str = "لا إله الا السلام";
pub const ARABIC_WITH_ID: &str = "راجع WEB-12 على https://example.com/a?b=1 اليوم";
pub const ENGLISH_WITH_ARABIC: &str = "Ship the تصميم الصفحة page today";
pub const ARABIC_DIGITS: &str = "المهمة ١٢٣ قبل ٢٠٢٦-١٢-٠٥";
pub const LONG_PARAGRAPH: &str = "هذه فقرة طويلة تشرح خطة العمل للأسبوع القادم وتذكر المهمة WEB-12 والمراجعة مع الفريق ثم نشر الصفحة الجديدة على الموقع بعد اختبارها على الأجهزة المختلفة والتأكد من أن كل شيء يعمل كما ينبغي";
pub const MARKDOWN: &str = "# عنوان الصفحة\n\nفقرة فيها **نص عريض** و[رابط](https://example.com) و`code`.\n\n- البند الأول\n- البند الثاني مع WEB-12\n\n> اقتباس قصير\n\n1. أولا\n2. ثانيا\n\n- [ ] مهمة لم تنته\n- [x] مهمة انتهت";

pub const SAMPLES: &[Sample] = &[
    Sample { name: "pure Arabic", text: PURE_ARABIC, rtl: true },
    Sample { name: "tashkeel", text: TASHKEEL, rtl: true },
    Sample { name: "lam-alef", text: LAM_ALEF, rtl: true },
    Sample { name: "Arabic with an id and a URL", text: ARABIC_WITH_ID, rtl: true },
    Sample { name: "English with an Arabic phrase", text: ENGLISH_WITH_ARABIC, rtl: false },
    Sample { name: "Arabic-Indic digits", text: ARABIC_DIGITS, rtl: true },
    Sample { name: "long paragraph", text: LONG_PARAGRAPH, rtl: true },
];
