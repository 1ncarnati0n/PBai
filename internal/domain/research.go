package domain

import "time"

// Paper is a source an idea can come from. Its ID is how it is looked up again:
// doi:10.1111/jofi.12365, arxiv:2310.01798 or isbn:9780691155593.
type Paper struct {
	ID        string   `json:"id"`
	Title     string   `json:"title"`
	Authors   []string `json:"authors"`
	Venue     string   `json:"venue" doc:"Journal, or publisher of a book"`
	Published string   `json:"published" doc:"Day, month or year, as the index gives it"`
	Kind      string   `json:"kind" enum:"journal,preprint,book,other" doc:"preprint: not reviewed"`
	Abstract  string   `json:"abstract" doc:"May be empty"`
	Retracted bool     `json:"retracted"`
	URL       string   `json:"url"`
}

type StoredPaper struct {
	Paper
	AddedAt time.Time `json:"addedAt"`
	ByUser  bool      `json:"byUser"`
}

// PaperNote is what the user wrote of a source; the newest counts.
type PaperNote struct {
	ID      string
	PaperID string
	At      time.Time
	Text    string
}

// PaperFetch is one look for new papers.
type PaperFetch struct {
	ID    string
	At    time.Time
	Added int
	Error string // empty when every index answered
}

// ResearchRun says what the agent read in one search for candidates.
type ResearchRun struct {
	RunID string // of the agent
	At    time.Time
	Read  []string // ids of papers
	None  string   // why it proposed nothing, in its words; empty when it did
}

// Candidate is a strategy the agent drew from papers, with what a check of it
// found. One with problems is kept but can never be registered.
type Candidate struct {
	ID    string
	RunID string
	At    time.Time
	Body  CandidateBody
}

type CandidateBody struct {
	Name       string       `json:"name"`
	Hypothesis string       `json:"hypothesis" doc:"Why it should work"`
	Against    string       `json:"against" doc:"Why it may not"`
	Spec       BacktestSpec `json:"spec"`
	Citations  []Citation   `json:"citations"`
	Problems   []string     `json:"problems" doc:"Why it was screened out; empty when it passed"`
}

type Citation struct {
	ID       string `json:"id" doc:"As the agent wrote it, tidied"`
	Title    string `json:"title" doc:"From the index when found; otherwise as the agent wrote it"`
	Quote    string `json:"quote"`
	Found    bool   `json:"found" doc:"The source exists under this id and title"`
	FromNote bool   `json:"fromNote" doc:"The quote is from the user's note, not from the abstract"`
	Venue    string `json:"venue"`
	Date     string `json:"date"`
	Kind     string `json:"kind" enum:"journal,preprint,book,other,"`
	URL      string `json:"url"`
}
