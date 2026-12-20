export default {
  projects: ["chromium", "firefox", "webkit"].map(browserName => ({name: browserName, use: {browserName}})),
  use: {reducedMotion: "reduce"},
  expect: {timeout: 10000},
};
