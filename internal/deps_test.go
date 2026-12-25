package internal

import (
	"bytes"
	"os/exec"
	"slices"
	"strings"
	"testing"
)

const module = "github.com/1ncarnati0n/PBai_backEnd/"

// What each package may import from this module (ARCHITECTURE §9-1). A new
// package fails until it is listed; cmd/ wires everything and is not checked.
var allowed = map[string][]string{
	"internal":                      {},
	"internal/domain":               {},
	"internal/classify":             {"internal/domain"},
	"internal/indicator":            {},
	"internal/analytics":            {"internal/domain", "internal/classify"},
	"internal/marketdata":           {"internal/domain"},
	"internal/marketdata/mock":      {"internal/domain", "internal/marketdata"},
	"internal/marketdata/public":    {"internal/domain", "internal/marketdata"},
	"internal/marketdata/toss":      {"internal/domain", "internal/marketdata"},
	"internal/papers":               {"internal/domain"},
	"internal/papers/mock":          {"internal/domain"},
	"internal/storage/sqlite":       {"internal/domain", "internal/storage/sqlite/dbgen"},
	"internal/storage/sqlite/dbgen": {},
	"internal/app":                  {"internal/domain", "internal/classify", "internal/analytics", "internal/indicator", "internal/marketdata"},
	// The tools of the agent are an entrance like REST: they call app and nothing below it.
	"internal/agent":        {"internal/app", "internal/domain"},
	"internal/agent/claude": {"internal/agent"},
	"internal/agent/mock":   {"internal/agent"},
	"internal/config":       {},
	"internal/jobs":         {"internal/app", "internal/domain"},
	// Exception from the first slice: layouts skip app and use the queries directly.
	"internal/workspace":         {"internal/storage/sqlite/dbgen"},
	"internal/transport/httpapi": {"internal/agent", "internal/app", "internal/domain", "internal/workspace"},
}

func TestDependencyDirection(t *testing.T) {
	out, err := exec.Command("go", "list", "-f", `{{.ImportPath}}{{range .Imports}} {{.}}{{end}}`, "./...").Output()
	if err != nil {
		t.Fatal(err)
	}
	for line := range strings.Lines(string(bytes.TrimSpace(out))) {
		f := strings.Fields(line)
		pkg := strings.TrimPrefix(f[0], module)
		ok, listed := allowed[pkg]
		if !listed {
			t.Errorf("%s is not in the allowed table", pkg)
			continue
		}
		for _, imp := range f[1:] {
			if rel, ours := strings.CutPrefix(imp, module); ours && !slices.Contains(ok, rel) {
				t.Errorf("%s must not import %s", pkg, rel)
			}
		}
	}
}
