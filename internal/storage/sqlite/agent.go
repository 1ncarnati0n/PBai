package sqlite

import (
	"context"
	"fmt"
	"time"

	"github.com/shopspring/decimal"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite/dbgen"
)

func (s *Store) AddAgentRun(ctx context.Context, r domain.AgentRun) error {
	return s.q.InsertAgentRun(ctx, dbgen.InsertAgentRunParams{ID: r.ID, ConversationID: r.ConversationID, AccountID: r.AccountID, Topic: r.Topic, StartedAt: formatTime(r.StartedAt), Question: r.Question})
}

func (s *Store) AgentRun(ctx context.Context, id string) (domain.AgentRun, error) {
	r, err := s.q.GetAgentRun(ctx, id)
	if err != nil {
		return domain.AgentRun{}, notFound(err)
	}
	return agentRun(r)
}

// AgentRuns lists the newest first.
func (s *Store) AgentRuns(ctx context.Context, limit int) ([]domain.AgentRun, error) {
	rows, err := s.q.ListAgentRuns(ctx, int64(limit))
	if err != nil {
		return nil, err
	}
	return agentRuns(rows)
}

// ConversationRuns lists the oldest first.
func (s *Store) ConversationRuns(ctx context.Context, id string) ([]domain.AgentRun, error) {
	rows, err := s.q.ListConversationRuns(ctx, id)
	if err != nil {
		return nil, err
	}
	return agentRuns(rows)
}

func agentRuns(rows []dbgen.AgentRun) ([]domain.AgentRun, error) {
	out := make([]domain.AgentRun, len(rows))
	for i, r := range rows {
		var err error
		if out[i], err = agentRun(r); err != nil {
			return nil, err
		}
	}
	return out, nil
}

func agentRun(r dbgen.AgentRun) (domain.AgentRun, error) {
	at, err := time.Parse(timeLayout, r.StartedAt)
	return domain.AgentRun{ID: r.ID, ConversationID: r.ConversationID, AccountID: r.AccountID, Topic: r.Topic, StartedAt: at, Question: r.Question}, err
}

func (s *Store) AddAgentEvent(ctx context.Context, e domain.AgentEvent) error {
	return s.q.InsertAgentEvent(ctx, dbgen.InsertAgentEventParams{ID: e.ID, RunID: e.RunID, At: formatTime(e.At), Kind: string(e.Kind), Body: e.Body})
}

// AgentEvents lists those of one run, oldest first.
func (s *Store) AgentEvents(ctx context.Context, runID string) ([]domain.AgentEvent, error) {
	rows, err := s.q.ListAgentEvents(ctx, runID)
	if err != nil {
		return nil, err
	}
	return agentEvents(rows)
}

// AgentPayments lists the calls of every run since a moment and what they cost.
func (s *Store) AgentPayments(ctx context.Context, since time.Time) ([]domain.AgentEvent, error) {
	rows, err := s.q.ListAgentPayments(ctx, formatTime(since))
	if err != nil {
		return nil, err
	}
	return agentEvents(rows)
}

func agentEvents(rows []dbgen.AgentEvent) ([]domain.AgentEvent, error) {
	out := make([]domain.AgentEvent, len(rows))
	for i, r := range rows {
		at, err := time.Parse(timeLayout, r.At)
		if err != nil {
			return nil, err
		}
		out[i] = domain.AgentEvent{ID: r.ID, RunID: r.RunID, At: at, Kind: domain.AgentEventKind(r.Kind), Body: r.Body}
	}
	return out, nil
}

// AddAgentSettings stores a new version. One that already exists is ErrConflict, never overwritten.
func (s *Store) AddAgentSettings(ctx context.Context, x domain.AgentSettings) error {
	n, err := s.q.InsertAgentSettings(ctx, dbgen.InsertAgentSettingsParams{Version: x.Version, SavedAt: formatTime(x.SavedAt), MonthlyLimitUsd: x.MonthlyLimitUSD.String()})
	if err == nil && n == 0 {
		return domain.ErrConflict
	}
	return err
}

// AgentSettings is ErrNotFound before the first save.
func (s *Store) AgentSettings(ctx context.Context) (domain.AgentSettings, error) {
	r, err := s.q.LatestAgentSettings(ctx)
	if err != nil {
		return domain.AgentSettings{}, notFound(err)
	}
	out := domain.AgentSettings{Version: r.Version}
	if out.SavedAt, err = time.Parse(timeLayout, r.SavedAt); err != nil {
		return out, err
	}
	if out.MonthlyLimitUSD, err = decimal.NewFromString(r.MonthlyLimitUsd); err != nil {
		return out, fmt.Errorf("agent settings version %d: %w", r.Version, err)
	}
	return out, nil
}

func (s *Store) AddLearningEvent(ctx context.Context, e domain.LearningEvent) error {
	return s.q.InsertLearningEvent(ctx, dbgen.InsertLearningEventParams{ID: e.ID, Topic: e.Topic, At: formatTime(e.At), Kind: string(e.Kind), Body: e.Body})
}

// LearningEvents lists those of every lesson, oldest first.
func (s *Store) LearningEvents(ctx context.Context) ([]domain.LearningEvent, error) {
	rows, err := s.q.ListLearningEvents(ctx)
	if err != nil {
		return nil, err
	}
	out := make([]domain.LearningEvent, len(rows))
	for i, r := range rows {
		at, err := time.Parse(timeLayout, r.At)
		if err != nil {
			return nil, err
		}
		out[i] = domain.LearningEvent{ID: r.ID, Topic: r.Topic, At: at, Kind: domain.LearningEventKind(r.Kind), Body: r.Body}
	}
	return out, nil
}
