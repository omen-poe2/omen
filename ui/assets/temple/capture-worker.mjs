// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Upstream: https://github.com/HonorCodes/a-temple-solver (modified for Omen PoE 2 1.0.1)

import { imageData, loadTemplates } from './capture-match.mjs'
import { readScreenshot } from './capture-read.mjs'

function scrambled(context) {
  context.fillStyle = 'rgb(60, 120, 180)'
  context.fillRect(0, 0, 4, 4)
  const { data } = context.getImageData(0, 0, 4, 4)
  return data.some((level, i) => Math.abs(level - [60, 120, 180, 255][i % 4]) > 12)
}

async function decode(blob) {
  const bitmap = await createImageBitmap(blob).catch(() => {
    throw 'picture'
  })
  try {
    const scale = Math.min(1, 2400 / bitmap.height, 5400 / bitmap.width)
    const w = Math.round(bitmap.width * scale),
      h = Math.round(bitmap.height * scale)
    const surface = new OffscreenCanvas(w, h)
    const context = surface.getContext('2d', { willReadFrequently: true })
    if (scrambled(context)) throw 'hidden'
    context.clearRect(0, 0, w, h)
    context.drawImage(bitmap, 0, 0, w, h)
    return imageData(context.getImageData(0, 0, w, h))
  } finally {
    bitmap.close()
  }
}

async function readAsset(path) {
  const url = new URL(path, import.meta.url)
  const response = await fetch(url).catch(() => null)
  if (!response?.ok) throw 'icons'
  return decode(await response.blob())
}

let templatesPromise = null
function getTemplates() {
  if (!templatesPromise) {
    templatesPromise = loadTemplates(readAsset).catch((problem) => {
      templatesPromise = null
      throw problem
    })
  }
  return templatesPromise
}

self.onmessage = async ({ data }) => {
  const wrapped = data && typeof data === 'object' && 'id' in data && 'blob' in data
  const id = wrapped ? data.id : undefined
  const file = wrapped ? data.blob : data
  try {
    const [image, templates] = await Promise.all([decode(file), getTemplates()])
    const result = readScreenshot(image, templates)
    self.postMessage(wrapped ? { id, result } : result)
  } catch (problem) {
    const error = typeof problem === 'string' ? problem : 'unknown'
    self.postMessage(wrapped ? { id, error } : { error })
  }
}
