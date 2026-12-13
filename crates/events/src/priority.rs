#[derive(Debug, PartialOrd, PartialEq, Ord, Eq)]
pub enum Priority {
    Highest,
    High,
    Normal,
    Low,
    Lowest,
    Monitor
}