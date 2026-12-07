//! A stand-in for the interface's language, so the card can be compiled without the app: English in, English out.
pub fn t(english: &str) -> &str {
    english
}
pub fn tf(template: &str, args: &[&str]) -> String {
    args.iter().fold(t(template).to_string(), |s, a| s.replacen("{}", a, 1))
}
