package marketdata

import (
	"errors"
	"time"
)

// Failures every provider reports the same way. The texts are shown to the
// user, so they never carry upstream text; wrap them with detail for the log.
var (
	ErrUpstream      = errors.New("증권사에서 자료를 받지 못했습니다. 잠시 뒤 다시 시도하세요")
	ErrForbidden     = errors.New("증권사가 접근을 막았습니다. 증권사 Open API 설정에 이 서버의 공인 IP가 등록되어 있는지 확인하세요")
	ErrUnknownSymbol = errors.New("그 시장에서 종목을 찾을 수 없습니다")
	ErrCredentials   = errors.New("증권사 인증에 실패했습니다. 서버의 API 키 설정을 확인하세요")
)

// RateLimitError: the provider refused for now. RetryAfter is at least a second.
type RateLimitError struct{ RetryAfter time.Duration }

func (*RateLimitError) Error() string {
	return "증권사 호출 한도를 넘었습니다. 잠시 뒤 다시 시도하세요"
}
