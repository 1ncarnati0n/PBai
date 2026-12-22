package config

import "testing"

func TestDailyCapture(t *testing.T) {
	t.Setenv("PBAI_API_TOKEN", "x")
	for value, want := range map[string]struct {
		hour, minute int
		on, ok       bool
	}{
		"":      {7, 0, true, true}, // unset: the default
		"18:30": {18, 30, true, true},
		"off":   {0, 0, false, true},
		"7":     {}, "25:00": {}, "07:00:00": {}, "on": {},
	} {
		t.Run(value, func(t *testing.T) { // each case restores the variable
			if value != "" {
				t.Setenv("PBAI_DAILY_CAPTURE", value)
			}
			c, err := Load()
			h, m, on, _ := c.DailyCaptureAt()
			if (err == nil) != want.ok || want.ok && (h != want.hour || m != want.minute || on != want.on) {
				t.Errorf("%d:%d on=%v err=%v", h, m, on, err)
			}
		})
	}
}
