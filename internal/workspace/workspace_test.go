package workspace

import (
	"encoding/json"
	"strings"
	"testing"
)

func TestValidateLayout(t *testing.T) {
	big := json.RawMessage(`{"x":"` + strings.Repeat("a", maxLayoutBytes) + `"}`)
	for _, tc := range []struct {
		name    string
		version int
		layout  json.RawMessage
		ok      bool
	}{
		{"normal", 1, json.RawMessage(`{"grid":{}}`), true},
		{"newer frontend", 2, json.RawMessage(`{"grid":{}}`), true},
		{"version zero", 0, json.RawMessage(`{"grid":{}}`), false},
		{"empty", 1, json.RawMessage(`{}`), false},
		{"too big", 1, big, false},
	} {
		if err := validateLayout(tc.version, tc.layout); (err == nil) != tc.ok {
			t.Errorf("%s: err = %v, want ok=%v", tc.name, err, tc.ok)
		}
	}
}
