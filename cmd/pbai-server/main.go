// Command pbai-server is the PBai backend: one process serves one data source.
package main

import (
	"context"
	"errors"
	"log/slog"
	"net"
	"net/http"
	"os"
	"os/signal"
	"syscall"
	"time"

	"github.com/1ncarnati0n/PBai_backEnd/internal/agent"
	"github.com/1ncarnati0n/PBai_backEnd/internal/agent/claude"
	agentmock "github.com/1ncarnati0n/PBai_backEnd/internal/agent/mock"
	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
	"github.com/1ncarnati0n/PBai_backEnd/internal/config"
	"github.com/1ncarnati0n/PBai_backEnd/internal/jobs"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata/mock"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata/public"
	"github.com/1ncarnati0n/PBai_backEnd/internal/marketdata/toss"
	"github.com/1ncarnati0n/PBai_backEnd/internal/papers"
	papersmock "github.com/1ncarnati0n/PBai_backEnd/internal/papers/mock"
	"github.com/1ncarnati0n/PBai_backEnd/internal/storage/sqlite"
	"github.com/1ncarnati0n/PBai_backEnd/internal/transport/httpapi"
	"github.com/1ncarnati0n/PBai_backEnd/internal/workspace"
)

var version = "dev" // set with -ldflags "-X main.version=..."

func main() {
	log := slog.New(slog.NewTextHandler(os.Stderr, nil))
	slog.SetDefault(log)
	if err := run(log); err != nil {
		log.Error("server stopped", "err", err)
		os.Exit(1)
	}
}

func run(log *slog.Logger) error {
	cfg, err := config.Load()
	if err != nil {
		return err
	}
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()

	db, schemaVersion, err := sqlite.Open(ctx, cfg.DBPath())
	if err != nil {
		return err
	}
	defer db.Close()
	store, err := sqlite.NewStore(ctx, db, cfg.Source)
	if err != nil {
		return err
	}

	if cfg.Source == "live" {
		log.Warn("LIVE: run only one live backend. Toss revokes the previous token on reissue and only accepts registered IPs.")
	}
	if host, _, _ := net.SplitHostPort(cfg.Addr); host != "127.0.0.1" && host != "localhost" && host != "::1" {
		log.Warn("listening beyond loopback without TLS: put it behind TLS or a private network", "addr", cfg.Addr)
	}

	var provider interface {
		marketdata.AccountReader
		marketdata.BarReader
		marketdata.Directory
		marketdata.QuoteReader
		marketdata.TransactionReader
	}
	switch cfg.Source {
	case "mock":
		provider = mock.New()
	case "live":
		provider = toss.New(cfg.TossClientID, cfg.TossClientSecret)
	}
	portfolio := app.NewPortfolio(provider, store)
	if err := portfolio.RegisterAccounts(ctx); err != nil {
		// Stored snapshots are still readable without the provider.
		log.Error("could not read the account list", "err", err)
	}

	securities := app.NewSecurities(provider, provider, store)
	go func() { // the listing takes about ten seconds; have it ready for the first search
		if err := securities.Warm(ctx); err != nil && ctx.Err() == nil {
			log.Warn("could not read the securities listing; the first search tries again", "err", err)
		}
	}()

	principles := app.NewPrinciples(store, portfolio)
	targets := app.NewTargets(store, portfolio, principles)
	ledger := app.NewLedger(provider, portfolio, securities)
	risk := app.NewRisk(ledger)
	alerts := app.NewAlerts(store, portfolio, targets, principles, risk)
	var history marketdata.HistoryReader = public.New()
	if cfg.History == "mock" {
		history = mock.New()
	}
	backtests := app.NewBacktests(store, history)
	strategies := app.NewStrategies(store, backtests, principles, alerts, provider)
	go jobs.KeepStrategies(ctx, strategies, log)
	var index app.PaperIndex = papers.New()
	if cfg.Research == "mock" {
		index = papersmock.New()
	}
	research := app.NewResearch(store, index, backtests, log)
	go jobs.KeepResearch(ctx, research, log)
	returns, profiles := app.NewReturns(ledger, store), app.NewProfiles(store)
	learning := app.NewLearning(store, portfolio, principles, risk, backtests)
	var model agent.Model
	switch cfg.Agent {
	case "claude":
		if model, err = claude.New(cfg.AnthropicKey, cfg.AgentModel); err != nil {
			return err
		}
	case "mock":
		model = agentmock.New()
	}
	helper := agent.New(store, agent.Sources{
		Portfolio: portfolio, Targets: targets, Returns: returns, Risk: risk, Principles: principles, Alerts: alerts,
		Strategies: strategies, Backtests: backtests, Learning: learning, Profiles: profiles, Research: research,
	}, model, log)
	defer helper.Close() // before the database: its end is stored
	watch := jobs.NewWatch(portfolio, alerts, log)
	go watch.Run(ctx)

	var dailyStatus func() app.DailyCaptureStatus
	if hour, minute, on, _ := cfg.DailyCaptureAt(); on {
		daily, err := jobs.NewDailyCapture(portfolio, hour, minute, log)
		if err != nil {
			return err
		}
		dailyStatus, daily.Done = daily.Status, watch.Captured
		go daily.Run(ctx)
	}

	srv := &http.Server{
		Addr: cfg.Addr,
		Handler: httpapi.NewHandler(httpapi.Deps{
			Version: version, Source: cfg.Source, SchemaVersion: schemaVersion,
			Workspaces: workspace.NewService(db), Portfolio: portfolio,
			Charts: app.NewCharts(provider, store, cfg.Source), Lines: app.NewLines(store), Securities: securities, Principles: principles, Targets: targets,
			Ledger: ledger, Returns: returns, Profiles: profiles, Learning: learning, Agent: helper, Research: research, DailyCapture: dailyStatus,
			Risk: risk, Alerts: alerts, Backtests: backtests, Strategies: strategies, Recheck: watch.Recheck,
		}, cfg.APIToken, cfg.AllowedOrigins),
		ReadHeaderTimeout: 10 * time.Second,
	}
	errc := make(chan error, 1)
	go func() { errc <- srv.ListenAndServe() }()
	log.Info("pbai-server listening", "addr", cfg.Addr, "source", cfg.Source, "db", cfg.DBPath(), "schema", schemaVersion, "version", version, "dailyCapture", cfg.DailyCapture, "agent", cfg.Agent, "research", cfg.Research)

	select {
	case err := <-errc:
		return err
	case <-ctx.Done():
	}
	shutdownCtx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	if err := srv.Shutdown(shutdownCtx); err != nil && !errors.Is(err, http.ErrServerClosed) {
		return err
	}
	return nil
}
