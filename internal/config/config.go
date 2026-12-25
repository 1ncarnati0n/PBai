// Package config reads the server settings from environment variables.
package config

import (
	"errors"
	"fmt"
	"path/filepath"
	"time"

	"github.com/caarlos0/env/v11"
)

type Config struct {
	// Source is the one data source this process serves: mock or live.
	Source   string `env:"PBAI_SOURCE" envDefault:"mock"`
	DBDir    string `env:"PBAI_DB_DIR" envDefault:"data"`
	Addr     string `env:"PBAI_ADDR" envDefault:"127.0.0.1:8780"`
	APIToken string `env:"PBAI_API_TOKEN,required,notEmpty"`
	// Toss credentials, required for live. Named as in the user's .env, without PBAI_.
	TossClientID     string `env:"TOSS_CLIENT_ID"`
	TossClientSecret string `env:"TOSS_CLIENT_SECRET"`
	// DailyCapture is the Korean time, HH:MM, at which every account is recorded each day; off disables it.
	DailyCapture string `env:"PBAI_DAILY_CAPTURE" envDefault:"07:00"`
	// History is where backtests get decades of market data: public downloads it, mock
	// invents it. Empty follows Source. It needs no account, so a mock server may use the real one.
	History string `env:"PBAI_HISTORY"`
	// Research is where papers are looked up: public asks open indexes, mock invents. Empty follows Source.
	Research string `env:"PBAI_RESEARCH"`
	// Agent answers questions: claude (paid, needs the key), mock (invented) or off. Empty
	// follows Source: mock never pays by accident, and live stays off until there is a key.
	Agent      string `env:"PBAI_AGENT"`
	AgentModel string `env:"PBAI_AGENT_MODEL" envDefault:"claude-opus-5-6"`
	// Not ANTHROPIC_API_KEY: that name would switch Claude Code to paid billing.
	AnthropicKey   string   `env:"PBAI_ANTHROPIC_API_KEY"`
	AllowedOrigins []string `env:"PBAI_ALLOWED_ORIGINS" envSeparator:"," envDefault:"http://localhost:5173,http://127.0.0.1:5173,http://localhost:4173,http://127.0.0.1:4173"`
}

func Load() (Config, error) {
	c, err := env.ParseAs[Config]()
	if err != nil {
		return c, err
	}
	if c.Source != "mock" && c.Source != "live" {
		return c, fmt.Errorf("PBAI_SOURCE must be mock or live, got %q", c.Source)
	}
	if c.Source == "live" && (c.TossClientID == "" || c.TossClientSecret == "") {
		return c, errors.New("PBAI_SOURCE=live needs TOSS_CLIENT_ID and TOSS_CLIENT_SECRET")
	}
	if c.History == "" {
		c.History = map[string]string{"mock": "mock", "live": "public"}[c.Source]
	}
	if c.History != "mock" && c.History != "public" {
		return c, fmt.Errorf("PBAI_HISTORY must be public or mock, got %q", c.History)
	}
	if c.Source == "live" && c.History == "mock" {
		return c, errors.New("PBAI_SOURCE=live refuses PBAI_HISTORY=mock: invented history beside a real account")
	}
	if c.Research == "" {
		c.Research = map[string]string{"mock": "mock", "live": "public"}[c.Source]
	}
	if c.Research != "mock" && c.Research != "public" {
		return c, fmt.Errorf("PBAI_RESEARCH must be public or mock, got %q", c.Research)
	}
	if c.Source == "live" && c.Research == "mock" {
		return c, errors.New("PBAI_SOURCE=live refuses PBAI_RESEARCH=mock: invented papers beside a real account")
	}
	if c.Agent == "" {
		switch {
		case c.Source == "mock":
			c.Agent = "mock"
		case c.AnthropicKey != "":
			c.Agent = "claude"
		default:
			c.Agent = "off"
		}
	}
	switch {
	case c.Agent != "mock" && c.Agent != "claude" && c.Agent != "off":
		return c, fmt.Errorf("PBAI_AGENT must be claude, mock or off, got %q", c.Agent)
	case c.Agent == "claude" && c.AnthropicKey == "":
		return c, errors.New("PBAI_AGENT=claude needs PBAI_ANTHROPIC_API_KEY")
	case c.Agent == "mock" && c.Source == "live":
		return c, errors.New("PBAI_SOURCE=live refuses PBAI_AGENT=mock: invented answers about a real account")
	}
	if _, _, _, err := c.DailyCaptureAt(); err != nil {
		return c, err
	}
	return c, nil
}

// DailyCaptureAt is the hour and minute of the daily capture; on is false when it is switched off.
func (c Config) DailyCaptureAt() (hour, minute int, on bool, err error) {
	if c.DailyCapture == "off" {
		return 0, 0, false, nil
	}
	t, err := time.Parse("15:04", c.DailyCapture)
	if err != nil {
		return 0, 0, false, fmt.Errorf("PBAI_DAILY_CAPTURE must be HH:MM (Korean time) or off, got %q", c.DailyCapture)
	}
	return t.Hour(), t.Minute(), true, nil
}

// DBPath keeps each source in its own file so LIVE and MOCK data never share a database.
func (c Config) DBPath() string { return filepath.Join(c.DBDir, c.Source, "pbai.db") }
