import {test} from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'

test('safe area styles use native values and fall back to environment insets', () => {
  const css = readFileSync(new URL('../src/styles/safe-area.css', import.meta.url), 'utf8')
  for (const side of ['top', 'right', 'bottom', 'left']) {
    assert.ok(css.includes(`--safe-area-${side}: var(--native-safe-${side}, env(safe-area-inset-${side}, 0px));`))
  }
})

test('the car entry keeps native inset fallbacks in shared styles', () => {
  const source = path => readFileSync(new URL('../src/' + path, import.meta.url), 'utf8')
  assert.doesNotMatch(source('large-screen/large-screen.css'), /var\(--safe-area-(?:top|right|bottom|left)\b/)
  for (const path of ['styles/components/layout.css', 'styles/components/creators.css', 'styles/components/import-matching.css', 'styles/components/comments.css', 'styles/media-features.css', 'features/chapters/chapters.css', 'features/comments/chapterEditor.css', 'features/search/search-history.css']) {
    assert.doesNotMatch(source(path), /var\(--safe-area-(?:top|right|bottom|left)\)/, path)
  }
})
