// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Upstream: https://github.com/HonorCodes/a-temple-solver (modified for Omen PoE 2 1.0.1)

import { planTurn } from './state.mjs'

self.onmessage = ({ data }) => {
  if (data && typeof data === 'object' && 'id' in data && 'state' in data) {
    try {
      self.postMessage({ id: data.id, plan: planTurn(data.state) })
    } catch (err) {
      self.postMessage({ id: data.id, error: String(err?.message || err) })
    }
    return
  }
  self.postMessage(planTurn(data))
}
