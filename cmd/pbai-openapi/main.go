// Command pbai-openapi prints the REST contract as OpenAPI JSON without
// starting a server or opening a database.
package main

import (
	"encoding/json"
	"os"

	"github.com/go-chi/chi/v5"

	"github.com/1ncarnati0n/PBai_backEnd/internal/transport/httpapi"
)

func main() {
	// A fixed version keeps the generated file stable across builds.
	api := httpapi.NewAPI(chi.NewRouter(), httpapi.Deps{Version: "1"})
	enc := json.NewEncoder(os.Stdout)
	enc.SetIndent("", "  ")
	if err := enc.Encode(api.OpenAPI()); err != nil {
		os.Exit(1)
	}
}
