// Package classify decides a holding's track, asset class and FX exposure.
// Manual overrides come first; the name rules live in rules.json, not in code.
package classify

import (
	_ "embed"
	"encoding/json"
	"slices"
	"strings"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

//go:embed rules.json
var rulesJSON []byte

type rules struct {
	KREtfIssuers     []string `json:"krEtfIssuers"`
	KRGlobalKeywords []string `json:"krGlobalKeywords"`
	KRHedgedMarkers  []string `json:"krHedgedMarkers"`
	USEtfTickers     []string `json:"usEtfTickers"`
	USEtfNameWords   []string `json:"usEtfNameWords"`
}

var defaultRules = func() rules {
	var r rules
	if err := json.Unmarshal(rulesJSON, &r); err != nil {
		panic("classify: bad rules.json: " + err.Error())
	}
	return r
}()

// Key identifies a security: market plus the code exactly as listed.
type Key struct {
	Market domain.Market
	Code   string
}

// Overrides are the user's manual classifications, keyed by upper-case code.
type Overrides map[Key]domain.Classification

// Classify applies overrides first, then the name rules for the holding's market.
func Classify(h domain.Holding, o Overrides) domain.Classification {
	if c, ok := o[Key{h.Market, strings.ToUpper(strings.TrimSpace(h.Code))}]; ok {
		c.Track = c.AssetClass.Track() // track follows the asset class, never set on its own
		return c
	}
	name := strings.ToUpper(h.Name)
	if h.Market == domain.MarketKR {
		if containsAny(name, defaultRules.KREtfIssuers) && containsAny(name, defaultRules.KRGlobalKeywords) {
			fx := domain.KRWUnhedgedGlobal
			if containsAny(name, defaultRules.KRHedgedMarkers) {
				fx = domain.KRWHedgedGlobal
			}
			return domain.Classification{Track: domain.KRWTrack, AssetClass: domain.KRListedGlobalETF, FxExposure: fx}
		}
		return domain.Classification{Track: domain.KRWTrack, AssetClass: domain.KREquity, FxExposure: domain.KRWPure}
	}
	class := domain.USEquity
	if slices.Contains(defaultRules.USEtfTickers, strings.ToUpper(strings.TrimSpace(h.Code))) || containsAny(name, defaultRules.USEtfNameWords) {
		class = domain.USETF
	}
	return domain.Classification{Track: domain.USDDirectTrack, AssetClass: class, FxExposure: domain.USDDirect}
}

// containsAny reports whether upperName holds any word, compared in upper case.
func containsAny(upperName string, words []string) bool {
	return slices.ContainsFunc(words, func(w string) bool { return strings.Contains(upperName, strings.ToUpper(w)) })
}
