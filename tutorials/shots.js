// The stills to approve, and the camera's places. Lengths in mm: x right, y away, z up; the unit stands at the origin.
export const VIEWS = {
  overhead: { from: [0, -1, 742], to: [0, -1, 48], fov: 22.6, lens: 1.5, up: [0, 1, 0] },
  beauty: { from: [-212, -432, 184], to: [8, 6, 53], fov: 26.5, lens: 6 },
  display: { from: [0, -96, 292], to: [0, 42, 54], fov: 25, lens: 3.5 },
  pads: { from: [-92, -222, 150], to: [-24, -70, 46], fov: 25, lens: 2.6 },
  cards: { from: [-215, -190, 120], to: [-181, -93, 2], fov: 25, lens: 1 },
};

// The machine as the manual's loop trim session leaves it when the bars appear: eight bars, REC blinking, pad 5 chosen.
export const BARS = {
  lights: { stereo: 1, gate: 1, 'bank-a-f': 1, rec: 1, 5: 1 },
  knobs: { volume: 0.68, 'ctrl-1': 0.98, 'ctrl-2': 0.5, 'ctrl-3': 0.5 },
  display: { segments: [0, 0, 0x7f], blue: 1, red: 0 },
};

export const EXPOSURE = 1.15;
