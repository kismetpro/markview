//! Screen-sized page boundaries over the continuous reading layout.
//!
//! A reader that pages instead of scrolling keeps the same laid-out column and
//! only changes which slice of it the screen shows. This module finds the page
//! starts at `page_height` intervals and backs the start up to the first line
//! crossing that interval when one would otherwise straddle the page edge.
//! Every page ends where the next one begins, so lines stay intact.

/// Document-y positions at which a paged reader may start a screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScreenPagination {
	/// The first page's top, which may follow a leading margin.
	pub offset: f32,
	/// Starts in ascending order, excluding `offset` itself.
	pub starts: Vec<f32>,
}

impl ScreenPagination {
	/// Whether a page starts at `y`, allowing a sub-pixel reading of geometry.
	pub fn starts_at(&self, y: f32) -> bool {
		(y - self.offset).abs() < 0.5
			|| self.starts.iter().any(|start| (*start - y).abs() < 0.5)
	}

	/// The start of the page that contains `y`.
	pub fn page_start(&self, y: f32) -> f32 {
		let at = self.starts.partition_point(|start| *start <= y + 0.5);
		if at == 0 {
			self.offset
		} else {
			self.starts[at - 1]
		}
	}

	/// Starts to keep in sync with a layout pass covering `known_height`.
	///
	/// Layout publishes prefixes. The page starts in that prefix are already
	/// final, so a reader can page while the remaining blocks are laid out.
	pub fn visible_pages(
		&self,
		known_height: f32,
	) -> impl Iterator<Item = f32> {
		std::iter::once(self.offset)
			.chain(self.starts.iter().copied())
			.take_while(move |start| *start < known_height.max(0.0))
	}

	/// The latest page start that is less than `height`, or `None` when the
	/// document has no readable height.
	pub fn last_start(&self, height: f32) -> Option<f32> {
		if height <= 0.0 {
			return None;
		}
		Some(
			self.starts
				.iter()
				.copied()
				.rfind(|start| *start < height)
				.unwrap_or(self.offset),
		)
	}
}

/// The height of one page, excluding any margin around the reading area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageSize {
	pub height: f32,
}

impl PageSize {
	const MIN: f32 = 40.0;

	pub fn new(height: f32) -> Self {
		Self {
			height: if height.is_finite() {
				height.max(Self::MIN)
			} else {
				Self::MIN
			},
		}
	}
}

/// One drawn line's document-y span and the y at which the next page must
/// start to keep it whole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineSpan {
	pub top: f32,
	pub bottom: f32,
}

impl LineSpan {
	/// The top a page needs when this line would otherwise be split.
	///
	/// A line's glyphs often extend a little above its reported top, so the
	/// break keeps one pixel of air above it. Without that, the pixels at
	/// the top of the glyph would still appear at the bottom of the page
	/// before.
	fn break_before(&self) -> f32 {
		(self.top - 1.0).max(0.0)
	}
}

/// Finds the starts of screen-sized pages in a laid-out document.
///
/// `offset` is the first drawn line above the document top, so the first page
/// does not open with the block's leading gap. `lines` are in reading order;
/// they may overlap because a formula or an image can share rows with text.
pub fn pages(
	offset: f32,
	height: f32,
	lines: &[LineSpan],
	page: PageSize,
) -> ScreenPagination {
	let mut starts = Vec::new();
	let mut current = offset;
	let content = lines
		.iter()
		.map(|line| line.bottom)
		.fold(offset, f32::max)
		.min(height);
	while current + page.height < content - 0.5 {
		let candidate = current + page.height;
		// A line starting before the page's bottom and ending after it moves
		// the next start above itself, so the line never lands in two pages.
		// A line that begins exactly at the break starts the next page there.
		// If the crossing line also begins above the current page, the screen
		// cannot hold it, so the page advances in full instead.
		let next = lines
			.iter()
			.find(|line| {
				line.bottom > candidate + 0.5
					&& line.top > current + 0.5
					&& line.top < candidate
			})
			.map_or(candidate, LineSpan::break_before);
		starts.push(next);
		current = next;
	}
	ScreenPagination { offset, starts }
}

#[cfg(test)]
mod tests {
	use super::*;

	fn line(top: f32, bottom: f32) -> LineSpan {
		LineSpan { top, bottom }
	}

	#[test]
	fn exact_page_heights_do_not_need_adjustment() {
		let lines = [line(0.0, 20.0), line(20.0, 40.0), line(40.0, 60.0)];
		let pages = pages(0.0, 120.0, &lines, PageSize::new(40.0));
		assert_eq!(
			pages,
			ScreenPagination {
				offset: 0.0,
				starts: vec![40.0],
			}
		);
	}

	#[test]
	fn a_line_crossing_the_bottom_moves_the_next_start_above_it() {
		let lines = [line(0.0, 30.0), line(30.0, 70.0)];
		let pages = pages(0.0, 200.0, &lines, PageSize::new(60.0));
		assert_eq!(pages.starts, [29.0]);
		assert_eq!(pages.page_start(55.0), 29.0);
		assert_eq!(pages.page_start(60.0), 29.0);
	}

	#[test]
	fn a_line_taller_than_the_page_still_makes_progress() {
		let lines = [line(0.0, 400.0)];
		let pages = pages(0.0, 401.0, &lines, PageSize::new(60.0));
		let starts: Vec<f32> = pages.starts;
		assert!(starts.windows(2).all(|pair| pair[1] > pair[0]));
		assert!(starts.iter().all(|start| *start < 401.0));
	}

	#[test]
	fn page_starts_cover_the_document_even_between_blocks() {
		let lines = [
			line(0.0, 20.0),
			line(20.0, 40.0),
			line(40.0, 60.0),
			line(60.0, 80.0),
			line(80.0, 100.0),
			line(100.0, 120.0),
		];
		let pages = pages(0.0, 500.0, &lines, PageSize::new(60.0));
		assert_eq!(pages.starts, [60.0]);
		assert_eq!(pages.page_start(90.0), 60.0);
	}

	#[test]
	fn the_first_page_follows_a_leading_margin() {
		let lines = [line(16.0, 40.0), line(40.0, 64.0), line(64.0, 88.0)];
		let pages = pages(16.0, 200.0, &lines, PageSize::new(48.0));
		assert_eq!(pages.offset, 16.0);
		assert_eq!(pages.starts, [64.0]);
		assert_eq!(pages.page_start(50.0), 16.0);
		assert_eq!(pages.page_start(70.0), 64.0);
	}
}
