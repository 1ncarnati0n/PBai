package analytics

// SimulateLag lets a test trade on another day than the engine does.
func (m Market) SimulateLag(r Rules, c Costs, krw bool, start, end, lag int) Path {
	return m.simulate(r, c, krw, start, end, lag)
}
