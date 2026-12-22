// Package config reads the server settings from environment variables.
package config

import (
	"errors"
	"fmt"
	"path/filepath"

	"github.com/caarlos0/env/v11"
)

type Config struct {
	// Source is the one data source this process serves: mock or live.
	Source   string `env:"PBAI_SOURCE" envDefault:"mock"`
	DBDir    string `env:"PBAI_DB_DIR" envDefault:"data"`
	Addr     string `env:"PBAI_ADDR" envDefault:"127.0.0.1:8780"`
	APIToken string `env:"PBAI_API_TOKEN,required,notEmpty"`
	// Toss credentials, required for live. Named as in the user's .env, without PBAI_.
	TossClientID     string   `env:"TOSS_CLIENT_ID"`
	TossClientSecret string   `env:"TOSS_CLIENT_SECRET"`
	AllowedOrigins   []string `env:"PBAI_ALLOWED_ORIGINS" envSeparator:"," envDefault:"http://localhost:5173,http://127.0.0.1:5173,http://localhost:4173,http://127.0.0.1:4173"`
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
	return c, nil
}

// DBPath keeps each source in its own file so LIVE and MOCK data never share a database.
func (c Config) DBPath() string { return filepath.Join(c.DBDir, c.Source, "pbai.db") }
