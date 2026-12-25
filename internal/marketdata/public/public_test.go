package public

import (
	"archive/zip"
	"bytes"
	"testing"

	"github.com/1ncarnati0n/PBai_backEnd/internal/domain"
)

func zipped(t *testing.T, text string) []byte {
	t.Helper()
	var b bytes.Buffer
	z := zip.NewWriter(&b)
	w, err := z.Create("x.csv")
	if err != nil {
		t.Fatal(err)
	}
	w.Write([]byte(text))
	z.Close()
	return b.Bytes()
}

func same(t *testing.T, got []domain.HistoryPoint, want ...domain.HistoryPoint) {
	t.Helper()
	if len(got) != len(want) {
		t.Fatalf("%v, want %v", got, want)
	}
	for i := range want {
		if got[i] != want[i] {
			t.Errorf("%v, want %v", got[i], want[i])
		}
	}
}

// The layouts are as published in December 2026; the numbers are invented.
func TestFactors(t *testing.T) {
	got, err := factors(zipped(t, "This file was created\n\n,Mkt-RF,SMB,HML,RF\n19260701,    0.11,   -0.23,   -0.28,    0.01\n19260702  ,-99.99 ,1,1,0.01\n19260706,-1.5,1,1,0.01\n\nCopyright\n"), 8, "Mkt-RF")
	if err != nil {
		t.Fatal(err)
	}
	same(t, got, domain.HistoryPoint{Date: "1926-07-01", Value: 0.11}, domain.HistoryPoint{Date: "1926-07-06", Value: -1.5})

	got, err = factors(zipped(t, ",Mkt-RF,SMB,HML,RF\n192607,2.9,1,1,0.22\n192608,2.6,1,1,0.25\n\n Annual Factors: January-December\n,Mkt-RF,SMB,HML,RF\n  1927,29.4,1,1,3.12\n"), 6, "RF")
	if err != nil {
		t.Fatal(err)
	}
	same(t, got, domain.HistoryPoint{Date: "1926-07-01", Value: 0.22}, domain.HistoryPoint{Date: "1926-08-01", Value: 0.25})
	if _, err := factors([]byte("<html>"), 8, "RF"); err == nil {
		t.Error("a web page was read as a file")
	}
}

func TestTenYear(t *testing.T) {
	got, err := tenYear([]byte("\"Series Description\",\"a\",\"b\"\n\"Time Period\",RIFLGFCY07_N.B,RIFLGFCY10_N.B\n1962-01-02,,4.01\n1962-01-03,1,ND\n1962-01-04,1,4.02\n"))
	if err != nil {
		t.Fatal(err)
	}
	same(t, got, domain.HistoryPoint{Date: "1962-01-02", Value: 4.01}, domain.HistoryPoint{Date: "1962-01-04", Value: 4.02})
}

func TestRates(t *testing.T) {
	same(t, rates([]byte(`<tr><th>14-<ABBR title="April">Apr-</ABBR>81&nbsp;</th><td>&nbsp;&nbsp;676.5000&nbsp;</td></tr>
<tr><th>&nbsp;2-<ABBR title="January">Jan-</ABBR>90&nbsp;</th><td>&nbsp;<ABBR title="No Data">&nbsp;ND</ABBR></td></tr>
<tr>
<th id="r1"> 3-JAN-00 </th>
<td>           1128.5000      </td>
</tr>`)), domain.HistoryPoint{Date: "1981-04-14", Value: 676.5}, domain.HistoryPoint{Date: "2000-01-03", Value: 1128.5})
}
