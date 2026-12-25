package httpapi

import (
	"encoding/json"
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/app"
)

func TestProfile(t *testing.T) {
	srv := newServer(t)
	auth, url := "Bearer "+token, srv.URL+"/api/v1/profile"
	read := func() (v app.ProfileView) {
		t.Helper()
		if err := json.NewDecoder(do(t, "GET", url, auth, "").Body).Decode(&v); err != nil {
			t.Fatal(err)
		}
		return v
	}
	if v := read(); v.Version != 0 || v.SavedAt != nil || v.Profile.BirthYear != nil || v.PensionYear != nil || v.PensionCreditPct != nil {
		t.Errorf("before any save: %+v", v)
	}
	for _, c := range []struct {
		body string
		want int
	}{
		{`{"baseVersion":0,"profile":{"name":" 민지 ","birthYear":1990,"incomeBand":"low"}}`, 200},
		{`{"baseVersion":0,"profile":{"name":"","birthYear":null,"incomeBand":"unknown"}}`, 409},
		{`{"baseVersion":1,"profile":{"name":"","birthYear":1899,"incomeBand":"unknown"}}`, 422},
		{`{"baseVersion":1,"profile":{"name":"","birthYear":9999,"incomeBand":"unknown"}}`, 422},
		{`{"baseVersion":1,"profile":{"name":"","birthYear":1990,"incomeBand":"rich"}}`, 422},
	} {
		if res := do(t, "PUT", url, auth, c.body); res.StatusCode != c.want {
			t.Errorf("%s = %d, want %d", c.body, res.StatusCode, c.want)
		}
	}
	if v := read(); v.Version != 1 || v.Profile.Name != "민지" || *v.PensionYear != 2045 || v.PensionCreditPct.String() != "16.5" {
		t.Errorf("saved: %+v", v)
	}
	// Taking an answer back makes it unknown again.
	do(t, "PUT", url, auth, `{"baseVersion":1,"profile":{"name":"민지","birthYear":null,"incomeBand":"high"}}`)
	if v := read(); v.Version != 2 || v.PensionYear != nil || v.PensionCreditPct.String() != "13.2" {
		t.Errorf("changed: %+v", v)
	}
}
