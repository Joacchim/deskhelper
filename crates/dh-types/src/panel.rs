/// A button of the panel; the Guide answers each press (D44, D45).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Button {
    Done,
    Repeat,
    Stuck,
    Yes,
    No,
    /// « Merci, j'ai réussi à accomplir mon objectif. »
    Thanks,
    Retry,
    Abandon,
    AskHelper,
}
