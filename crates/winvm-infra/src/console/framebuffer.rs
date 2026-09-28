use anyhow::{Result, ensure};
use vnc::Rect;

use super::Frame;

#[derive(Default)]
pub(super) struct Framebuffer {
    width: u16,
    height: u16,
    pixels: Vec<u8>,
    dirty: bool,
}

impl Framebuffer {
    pub(super) fn resize(&mut self, width: u16, height: u16) -> Result<()> {
        let count = usize::from(width) * usize::from(height);
        ensure!(
            width > 0 && height > 0 && width <= 8192 && height <= 8192 && count <= 8_294_400,
            "unsupported console dimensions"
        );
        self.width = width;
        self.height = height;
        self.pixels = vec![0; count * 4];
        for pixel in self.pixels.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        self.dirty = true;
        Ok(())
    }

    fn validate(&self, rect: Rect) -> Result<()> {
        ensure!(
            rect.width > 0
                && rect.height > 0
                && u32::from(rect.x) + u32::from(rect.width) <= u32::from(self.width)
                && u32::from(rect.y) + u32::from(rect.height) <= u32::from(self.height),
            "console rectangle lies outside the framebuffer"
        );
        Ok(())
    }

    pub(super) fn draw(&mut self, rect: Rect, pixels: &[u8]) -> Result<()> {
        self.validate(rect)?;
        let stride = usize::from(rect.width) * 4;
        ensure!(
            pixels.len() == stride * usize::from(rect.height),
            "incorrect console pixel data length"
        );
        for (row, source) in pixels.chunks_exact(stride).enumerate() {
            let start =
                ((usize::from(rect.y) + row) * usize::from(self.width) + usize::from(rect.x)) * 4;
            let target = &mut self.pixels[start..start + stride];
            target.copy_from_slice(source);
            // RFB's fourth byte is padding, not alpha.
            for pixel in target.as_chunks_mut::<4>().0 {
                pixel[3] = 255;
            }
        }
        self.dirty = true;
        Ok(())
    }

    pub(super) fn copy(&mut self, destination: Rect, source: Rect) -> Result<()> {
        self.validate(destination)?;
        self.validate(source)?;
        ensure!(
            (destination.width, destination.height) == (source.width, source.height),
            "console copy dimensions differ"
        );
        let stride = usize::from(source.width) * 4;
        // Copy bottom-up for downward overlaps, as required by RFB CopyRect.
        for index in 0..usize::from(source.height) {
            let row = if destination.y > source.y {
                usize::from(source.height) - index - 1
            } else {
                index
            };
            let from = ((usize::from(source.y) + row) * usize::from(self.width)
                + usize::from(source.x))
                * 4;
            let to = ((usize::from(destination.y) + row) * usize::from(self.width)
                + usize::from(destination.x))
                * 4;
            self.pixels.copy_within(from..from + stride, to);
        }
        self.dirty = true;
        Ok(())
    }

    pub(super) const fn dirty(&self) -> bool {
        self.dirty
    }

    pub(super) fn frame(&mut self) -> Frame {
        self.dirty = false;
        Frame {
            width: self.width,
            height: self.height,
            rgba: bytes::Bytes::copy_from_slice(&self.pixels),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_copies_preserve_source_pixels_and_opaque_alpha() -> Result<()> {
        let mut framebuffer = Framebuffer::default();
        framebuffer.resize(3, 3)?;
        let pixels: Vec<_> = (1..=9).flat_map(|value| [value, 0, 0, 0]).collect();
        framebuffer.draw(
            Rect {
                x: 0,
                y: 0,
                width: 3,
                height: 3,
            },
            &pixels,
        )?;
        framebuffer.copy(
            Rect {
                x: 0,
                y: 1,
                width: 3,
                height: 2,
            },
            Rect {
                x: 0,
                y: 0,
                width: 3,
                height: 2,
            },
        )?;
        let frame = framebuffer.frame();
        assert_eq!(
            frame
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .map(|pixel| pixel[0])
                .collect::<Vec<_>>(),
            [1, 2, 3, 1, 2, 3, 4, 5, 6]
        );
        assert!(
            frame
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 255)
        );
        framebuffer.copy(
            Rect {
                x: 1,
                y: 0,
                width: 2,
                height: 3,
            },
            Rect {
                x: 0,
                y: 0,
                width: 2,
                height: 3,
            },
        )?;
        assert_eq!(
            framebuffer
                .frame()
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .map(|pixel| pixel[0])
                .collect::<Vec<_>>(),
            [1, 1, 2, 1, 1, 2, 4, 4, 5]
        );
        assert!(
            framebuffer
                .draw(
                    Rect {
                        x: 3,
                        y: 0,
                        width: 1,
                        height: 1
                    },
                    &[0; 4]
                )
                .is_err()
        );
        Ok(())
    }
}
