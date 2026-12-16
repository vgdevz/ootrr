// Where the race relay runs. Empty means the same site as this page, which is
// how race/relay/dev.mjs serves it. The pages workflow writes the deployed
// relay's address here from the RACE_RELAY_URL repository variable, and a
// `?relay=https://...` link overrides it (for a self-hosted relay).
window.OOTRR_RELAY = "";
