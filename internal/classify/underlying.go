package classify

import (
	_ "embed"
	"encoding/json"
	"maps"
	"regexp"
	"slices"
	"strings"
)

//go:embed underlyings.json
var underlyingsJSON []byte

// Asset is something several funds follow: an index, a commodity, a coin.
type Asset struct {
	ID    string `json:"id"`
	Label string `json:"label"`
}

// followed maps securities (by ID) and Korean fund names to what they follow.
type followed struct {
	assets  []Asset
	codes   map[string]string
	krNames map[string]string
	issuers []string
	strip   *strings.Replacer
}

var underlyings = func() followed {
	var r struct {
		Issuers []string `json:"krIssuers"`
		Strip   []string `json:"krStrip"`
		Assets  []struct {
			Asset
			KRNames []string `json:"krNames"`
			KR      []string `json:"kr"`
			US      []string `json:"us"`
		} `json:"assets"`
		Securities map[string]string `json:"securities"`
	}
	if err := json.Unmarshal(underlyingsJSON, &r); err != nil {
		panic("classify: bad underlyings.json: " + err.Error())
	}
	f := followed{codes: maps.Clone(r.Securities), krNames: map[string]string{}, issuers: r.Issuers}
	var pairs []string
	for _, w := range r.Strip {
		pairs = append(pairs, w, "")
	}
	f.strip = strings.NewReplacer(pairs...)
	for _, a := range r.Assets {
		f.assets = append(f.assets, a.Asset)
		for _, n := range a.KRNames {
			f.krNames[n] = a.ID
		}
		for _, c := range a.KR {
			f.codes["KR:"+c] = a.ID
		}
		for _, c := range a.US {
			f.codes["US:"+c] = a.ID
		}
	}
	return f
}()

// Assets lists the known assets in table order.
func Assets() []Asset { return slices.Clone(underlyings.assets) }

// ID names a security as an underlying: "US:RGTI".
func (k Key) ID() string { return string(k.Market) + ":" + k.Code }

var securityID = regexp.MustCompile(`^(KR|US):[A-Z0-9.-]{1,16}$`)

// ValidUnderlying accepts a known asset or a security's ID.
func ValidUnderlying(id string) bool {
	return securityID.MatchString(id) || slices.ContainsFunc(underlyings.assets, func(a Asset) bool { return a.ID == id })
}

// Underlying is what the rules say a security follows; without a rule, itself.
func Underlying(k Key, name string) (id string, byRule bool) {
	if id, ok := underlyings.codes[k.ID()]; ok {
		return id, true
	}
	issuer, rest, ok := strings.Cut(strings.ToUpper(strings.TrimSpace(name)), " ")
	if k.Market == "KR" && ok && slices.Contains(underlyings.issuers, issuer) {
		if id, ok := underlyings.krNames[underlyings.strip.Replace(rest)]; ok {
			return id, true
		}
	}
	return k.ID(), false
}
