package httpapi

import (
	"encoding/json"
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
)

// Without the job the endpoint still answers, as switched off.
func TestDailyCaptureOff(t *testing.T) {
	srv := newServer(t)
	var s app.DailyCaptureStatus
	res := do(t, "GET", srv.URL+"/api/v1/jobs/daily-capture", "Bearer "+token, "")
	if err := json.NewDecoder(res.Body).Decode(&s); err != nil || res.StatusCode != 200 || s.Enabled || s.Next != nil || s.Last != nil {
		t.Errorf("status %d, %+v, %v", res.StatusCode, s, err)
	}
}
