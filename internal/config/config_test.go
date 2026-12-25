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

func TestAgentNeverPaysByAccident(t *testing.T) {
	for _, tc := range []struct{ source, agent, key, want string }{
		{"mock", "", "", "mock"},
		{"mock", "", "k", "mock"}, // a key in .env does not make a test server pay
		{"mock", "claude", "k", "claude"},
		{"mock", "claude", "", ""},
		{"live", "", "", "off"},
		{"live", "", "k", "claude"},
		{"live", "mock", "k", ""},
		{"live", "off", "k", "off"},
		{"mock", "gpt", "", ""},
	} {
		t.Run(tc.source+tc.agent+tc.key, func(t *testing.T) {
			for k, v := range map[string]string{"PBAI_API_TOKEN": "x", "TOSS_CLIENT_ID": "x", "TOSS_CLIENT_SECRET": "x",
				"PBAI_SOURCE": tc.source, "PBAI_AGENT": tc.agent, "PBAI_ANTHROPIC_API_KEY": tc.key} {
				t.Setenv(k, v)
			}
			c, err := Load()
			if (err == nil) != (tc.want != "") || err == nil && c.Agent != tc.want {
				t.Errorf("%q %v", c.Agent, err)
			}
		})
	}
}

func TestResearchFollowsSource(t *testing.T) {
	for _, tc := range []struct{ source, research, want string }{
		{"mock", "", "mock"}, {"mock", "public", "public"}, {"live", "", "public"}, {"live", "mock", ""}, {"mock", "x", ""},
	} {
		t.Run(tc.source+tc.research, func(t *testing.T) {
			for k, v := range map[string]string{"PBAI_API_TOKEN": "x", "TOSS_CLIENT_ID": "x", "TOSS_CLIENT_SECRET": "x", "PBAI_SOURCE": tc.source, "PBAI_RESEARCH": tc.research} {
				t.Setenv(k, v)
			}
			c, err := Load()
			if (err == nil) != (tc.want != "") || err == nil && c.Research != tc.want {
				t.Errorf("%q %v", c.Research, err)
			}
		})
	}
}
