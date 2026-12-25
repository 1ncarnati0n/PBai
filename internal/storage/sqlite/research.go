package sqlite

import (
	"context"
	"encoding/json"
	"fmt"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite/dbgen"
)

// AddPaper keeps the first copy; false when it was there already.
func (s *Store) AddPaper(ctx context.Context, p domain.StoredPaper) (bool, error) {
	body, err := json.Marshal(p.Paper)
	if err != nil {
		return false, err
	}
	by := int64(0)
	if p.ByUser {
		by = 1
	}
	n, err := s.q.InsertPaper(ctx, dbgen.InsertPaperParams{ID: p.ID, AddedAt: formatTime(p.AddedAt), ByUser: by, Body: string(body)})
	return n > 0, err
}

// Papers lists the latest added first.
func (s *Store) Papers(ctx context.Context) ([]domain.StoredPaper, error) {
	rows, err := s.q.ListPapers(ctx)
	if err != nil {
		return nil, err
	}
	out := make([]domain.StoredPaper, len(rows))
	for i, r := range rows {
		if err := json.Unmarshal([]byte(r.Body), &out[i].Paper); err != nil {
			return nil, fmt.Errorf("paper %s: %w", r.ID, err)
		}
		out[i].ByUser = r.ByUser != 0
		if out[i].AddedAt, err = time.Parse(timeLayout, r.AddedAt); err != nil {
			return nil, err
		}
	}
	return out, nil
}

func (s *Store) AddPaperNote(ctx context.Context, n domain.PaperNote) error {
	return s.q.InsertPaperNote(ctx, dbgen.InsertPaperNoteParams{ID: n.ID, PaperID: n.PaperID, At: formatTime(n.At), Text: n.Text})
}

// PaperNotes lists the oldest first.
func (s *Store) PaperNotes(ctx context.Context) ([]domain.PaperNote, error) {
	rows, err := s.q.ListPaperNotes(ctx)
	if err != nil {
		return nil, err
	}
	out := make([]domain.PaperNote, len(rows))
	for i, r := range rows {
		at, err := time.Parse(timeLayout, r.At)
		if err != nil {
			return nil, err
		}
		out[i] = domain.PaperNote{ID: r.ID, PaperID: r.PaperID, At: at, Text: r.Text}
	}
	return out, nil
}

func (s *Store) AddPaperFetch(ctx context.Context, f domain.PaperFetch) error {
	return s.q.InsertPaperFetch(ctx, dbgen.InsertPaperFetchParams{ID: f.ID, At: formatTime(f.At), Added: int64(f.Added), Error: f.Error})
}

// PaperFetches lists the latest first.
func (s *Store) PaperFetches(ctx context.Context, limit int) ([]domain.PaperFetch, error) {
	rows, err := s.q.ListPaperFetches(ctx, int64(limit))
	if err != nil {
		return nil, err
	}
	out := make([]domain.PaperFetch, len(rows))
	for i, r := range rows {
		at, err := time.Parse(timeLayout, r.At)
		if err != nil {
			return nil, err
		}
		out[i] = domain.PaperFetch{ID: r.ID, At: at, Added: int(r.Added), Error: r.Error}
	}
	return out, nil
}

// AddResearchRun keeps a run with all its candidates, or nothing.
func (s *Store) AddResearchRun(ctx context.Context, r domain.ResearchRun, found []domain.Candidate) error {
	read, err := json.Marshal(r.Read)
	if err != nil {
		return err
	}
	tx, err := s.db.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	defer tx.Rollback()
	q := s.q.WithTx(tx)
	if err := q.InsertResearchRun(ctx, dbgen.InsertResearchRunParams{RunID: r.RunID, At: formatTime(r.At), Read: string(read), None: r.None}); err != nil {
		return err
	}
	for _, c := range found {
		body, err := json.Marshal(c.Body)
		if err != nil {
			return err
		}
		if err := q.InsertCandidate(ctx, dbgen.InsertCandidateParams{ID: c.ID, RunID: r.RunID, At: formatTime(c.At), Body: string(body)}); err != nil {
			return err
		}
	}
	return tx.Commit()
}

// ResearchRuns lists the latest first.
func (s *Store) ResearchRuns(ctx context.Context) ([]domain.ResearchRun, error) {
	rows, err := s.q.ListResearchRuns(ctx)
	if err != nil {
		return nil, err
	}
	out := make([]domain.ResearchRun, len(rows))
	for i, r := range rows {
		out[i] = domain.ResearchRun{RunID: r.RunID, None: r.None}
		if err := json.Unmarshal([]byte(r.Read), &out[i].Read); err != nil {
			return nil, fmt.Errorf("research run %s: %w", r.RunID, err)
		}
		if out[i].At, err = time.Parse(timeLayout, r.At); err != nil {
			return nil, err
		}
	}
	return out, nil
}

// Candidates lists the latest first.
func (s *Store) Candidates(ctx context.Context) ([]domain.Candidate, error) {
	rows, err := s.q.ListCandidates(ctx)
	if err != nil {
		return nil, err
	}
	out := make([]domain.Candidate, len(rows))
	for i, r := range rows {
		if out[i], err = candidate(r); err != nil {
			return nil, err
		}
	}
	return out, nil
}

func (s *Store) Candidate(ctx context.Context, id string) (domain.Candidate, error) {
	r, err := s.q.GetCandidate(ctx, id)
	if err != nil {
		return domain.Candidate{}, notFound(err)
	}
	return candidate(r)
}

func candidate(r dbgen.Candidate) (domain.Candidate, error) {
	c := domain.Candidate{ID: r.ID, RunID: r.RunID}
	if err := json.Unmarshal([]byte(r.Body), &c.Body); err != nil {
		return c, fmt.Errorf("candidate %s: %w", r.ID, err)
	}
	var err error
	c.At, err = time.Parse(timeLayout, r.At)
	return c, err
}
