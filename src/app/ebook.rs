//! E-book paging: screen-sized pages over the continuous reading layout.
use super::{App, SendEvent};
use crate::pagination::{PageSize, ScreenPagination, pages};
use markview_layout::scene::{Draw, LayoutSnapshot};

/// One paging pass, kept while the layout and viewport it names stay current.
pub(super) struct PaginationCache {
	revision: markview_document::DocumentRevision,
	content: markview_document::ContentKey,
	presentation: u64,
	blocks: usize,
	height: f32,
	width: f32,
	viewport: f32,
	pub(super) pages: ScreenPagination,
}

/// The page starts the current layout and viewport produce.
fn pagination(
	snapshot: &LayoutSnapshot,
	viewport: f32,
) -> (ScreenPagination, f32) {
	let mut offset = f32::INFINITY;
	let mut bottom = 0.0_f32;
	let mut lines = Vec::new();
	for block in &snapshot.blocks {
		let layout = &block.layout;
		let y = block.y;
		for text in layout
			.text
			.iter()
			.enumerate()
			.filter(|(index, _)| block.text_visible(*index))
			.map(|(_, text)| text)
		{
			for cluster in &text.clusters {
				if let Some(rect) = block.rect(cluster.command, cluster.rect) {
					let top = y + rect.y;
					let end = top + rect.h;
					offset = offset.min(top);
					bottom = bottom.max(end);
					lines
						.push(crate::pagination::LineSpan { top, bottom: end });
				}
			}
		}
		for (command, draw) in layout.draws.iter().enumerate() {
			let vertical = matches!(
				draw,
				Draw::Image { .. } | Draw::Math { .. } | Draw::Icon { .. }
			);
			if !vertical {
				continue;
			}
			if block
				.rect(command, crate::layout::Rect::default())
				.is_none()
			{
				continue;
			}
			let (top, span) = match draw {
				Draw::Image { rect, .. } => (y + rect.y, rect.h),
				Draw::Math { math, .. } => (y, math.ascent + math.descent),
				Draw::Icon { size, .. } => (y, size),
				_ => continue,
			};
			let end = top + span;
			offset = offset.min(top);
			bottom = bottom.max(end);
			lines.push(crate::pagination::LineSpan { top, bottom: end });
		}
	}
	let offset = if offset.is_finite() { offset } else { 0.0 };
	// `pages` measures the document from its own top, so the loop that
	// collects lines below the first one shifts them by `offset`.
	let mut spans = lines;
	for span in &mut spans {
		span.top -= offset;
		span.bottom -= offset;
	}
	let height = snapshot.height.max(bottom);
	let mut pages =
		pages(0.0, height - offset, &spans, PageSize::new(viewport));
	pages.offset = offset;
	for start in &mut pages.starts {
		*start += offset;
	}
	// The continuous reader stops at `scroll_limit`, so a page start beyond
	// that one could never be reached. Keep the final page at the bottom of
	// the readable extent; its overlap with the previous page is harmless.
	let limit = snapshot.scroll_limit(viewport);
	pages.offset = pages.offset.min(limit.max(0.0));
	pages.starts.retain(|start| *start <= limit + 0.5);
	let last = pages.starts.last().copied().unwrap_or(pages.offset);
	if limit > last + 0.5 {
		pages.starts.push(limit);
	}
	(pages, height)
}

impl<P: SendEvent> App<P> {
	/// Whether the reader presents one screen-sized page at a time.
	pub(super) fn ebook_mode(&self) -> bool {
		self.preferences.values.ebook_mode
	}

	/// Whether volume keys may turn pages: e-book mode owns the reading
	/// surface, with no panel, overlay, search box or text input above it.
	pub(super) fn ebook_volume_paging(&self) -> bool {
		self.ebook_mode()
			&& !self.dialog_open
			&& !self.interaction.panel_open()
			&& !self.interaction.overlays.modal_open()
			&& !self.interaction.overlays.quick_open.open()
			&& !self.interaction.overlays.viewer_open()
			&& !self.interaction.overlays.outline.open()
			&& !self.readers.session.search.open
			&& !self.phone_folder_open()
			&& self.focused_input().is_none()
	}

	/// Publishes the Android key claim before any key that could observe it.
	pub(super) fn sync_ebook_key_input(&self) {
		markview_platform::android::set_ebook_volume_paging(
			self.ebook_volume_paging(),
		);
	}

	/// The current layout's page starts, rebuilt only when its geometry changes.
	pub(super) fn ebook_pagination(&mut self) -> &ScreenPagination {
		let viewport = self.viewport();
		let snapshot = &self.readers.session.display.snapshot;
		let current = self.ebook_pages.as_ref().is_some_and(|cache| {
			cache.revision == snapshot.revision
				&& cache.content == snapshot.content_id
				&& cache.presentation == snapshot.presentation_key
				&& cache.blocks == snapshot.blocks.len()
				&& cache.height == snapshot.height
				&& cache.width == snapshot.width
				&& cache.viewport == viewport
		});
		if !current {
			let (pages, height) = pagination(snapshot, viewport);
			self.ebook_pages = Some(PaginationCache {
				revision: snapshot.revision,
				content: snapshot.content_id,
				presentation: snapshot.presentation_key,
				blocks: snapshot.blocks.len(),
				height,
				width: snapshot.width,
				viewport,
				pages,
			});
		}
		&self.ebook_pages.as_ref().unwrap().pages
	}

	/// Snaps the current offset to the page that contains it.
	pub(super) fn ebook_settle(&mut self) {
		if !self.ebook_mode() {
			return;
		}
		// Compute the list before borrowing the offset: the cache borrows
		// `self` mutably, and the page start needs the later value.
		self.ebook_pagination();
		self.readers.session.cancel_scroll_animation();
		self.readers.session.scrolling.offset = self
			.ebook_pages
			.as_ref()
			.unwrap()
			.pages
			.page_start(self.readers.session.scrolling.offset);
		self.readers.session.scrolling.target = None;
		self.readers.session.scrolling.fit(
			markview_interaction::ScrollBounds {
				max: self.readers.session.display.snapshot.height,
				complete: true,
			},
		);
	}

	/// Turns one page. `forward` chooses the next page; otherwise the previous.
	pub(super) fn ebook_turn(&mut self, forward: bool) -> bool {
		if !self.ebook_mode() {
			return false;
		}
		if self.readers.session.display.snapshot.blocks.is_empty() {
			return false;
		}
		let viewport = self.viewport();
		let current = self.readers.session.scrolling.offset;
		let max = self.readers.session.display.snapshot.scroll_limit(viewport);
		self.ebook_pagination();
		let last = self.ebook_pages.as_ref().map_or(0.0, |cache| cache.height);
		let pages = &self.ebook_pages.as_ref().unwrap().pages;
		let next = if forward {
			pages
				.last_start(last)
				.filter(|last| *last > current + 0.5)
				.map(|last| {
					pages
						.starts
						.iter()
						.copied()
						.find(|start| *start > current + 0.5)
						.unwrap_or(last)
				})
		} else {
			pages
				.starts
				.iter()
				.copied()
				.filter(|start| *start < current - 0.5)
				.last()
				.or_else(|| {
					(current > pages.offset + 0.5).then_some(pages.offset)
				})
		};
		let Some(next) = next.filter(|next| (*next - current).abs() > 0.5)
		else {
			return false;
		};
		let next = next.min(max);
		self.readers.session.cancel_scroll_animation();
		self.readers.session.scrolling.offset = next;
		self.readers.session.scrolling.target = None;
		self.readers.session.scrolling.fit(
			markview_interaction::ScrollBounds {
				max: self.readers.session.display.snapshot.height,
				complete: true,
			},
		);
		// A seek reuses whatever part of the layout the worker already
		// published, instead of waiting for a viewport-sized prefix.
		self.worker
			.prioritize(self.readers.session.coverage(viewport));
		self.after_scroll();
		true
	}

	/// The page zone under a reading-area point, when e-book mode owns it.
	pub(super) fn ebook_zone(&self, x: f32, y: f32) -> Option<bool> {
		if !self.ebook_mode()
			|| self.interaction.panel_open()
			|| self.interaction.overlays.modal_open()
			|| self.interaction.overlays.quick_open.open()
			|| self.interaction.overlays.viewer_open()
			|| self.interaction.overlays.outline.open()
			|| self.tab_strip.drag.is_some()
			|| x < self.folder_chrome_inset()
		{
			return None;
		}
		let clip = self.ebook_reading_geometry().clip();
		if !clip.contains(x, y) {
			return None;
		}
		Some(x >= clip.x + clip.w * 0.5)
	}

	/// The reading geometry a rendered page uses, from the current cache.
	///
	/// Hit testing uses this too, so a point below a backed-up page break is
	/// neither visible nor clickable until the reader turns the page.
	pub(super) fn ebook_reading_geometry(
		&self,
	) -> markview_layout::scene::Viewport {
		let mut geometry = self.view_geometry();
		if !self.ebook_mode() {
			return geometry;
		}
		let Some(cache) = self.ebook_pages.as_ref() else {
			return geometry;
		};
		let start = self.readers.session.scrolling.offset;
		let end = cache
			.pages
			.starts
			.iter()
			.copied()
			.find(|next| *next > start + 0.5)
			.unwrap_or(cache.height);
		if end <= start {
			return geometry;
		}
		geometry.bottom =
			(geometry.height - geometry.top - (end - start)).max(0.0);
		geometry
	}

	/// The reading viewport that shows one page and no sliver of the next.
	///
	/// The continuous view scrolls to a page start; the renderer's own clip
	/// still ends at the bottom of its viewport. A row crossing that edge is
	/// cut by the ordinary clip, and the host narrows the clip to the next
	/// page start so the row's lower half is not also drawn here.
	pub(super) fn ebook_view_geometry(
		&mut self,
	) -> markview_layout::scene::Viewport {
		self.ebook_pagination();
		self.ebook_reading_geometry()
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{
		app::SendEvent,
		cli::{LaunchOptions, Mode},
		layout::LayoutEngine,
		worker::ReaderSnapshot,
	};

	#[derive(Clone)]
	struct Proxy;
	impl SendEvent for Proxy {
		fn try_send(&self, _: super::super::Event) -> bool {
			true
		}
	}

	fn app_with(source: &str, viewport: f32) -> App<Proxy> {
		let mut app = App::new(
			LaunchOptions {
				offline: true,
				mode: Mode::Smoke,
				options: crate::test_support::options(),
				..Default::default()
			},
			Proxy,
		);
		let parsed = markview_commonmark::parse(source);
		let document = std::sync::Arc::new(parsed.document);
		let snapshot = LayoutEngine::new().layout(&document, &app.options());
		app.readers.session.accept(
			ReaderSnapshot {
				blocked_images: Default::default(),
				document: crate::loaded::LoadedDocument::semantic(document),
				layout: snapshot,
				content_version: 1,
				complete: true,
				parse_complete: true,
				remote_deferred: 0,
			},
			viewport,
			None,
		);
		app.readers.session.path = Some("ebook.md".into());
		app.readers.session.snapshot_complete = true;
		app.readers.session.display.viewport = viewport;
		app
	}

	#[test]
	fn pages_are_screen_sized_and_turn_without_a_scroll_animation() {
		let source = "word ".repeat(4_000);
		let mut app = app_with(&source, 400.0);
		app.preferences.values.ebook_mode = true;
		let first = app.ebook_pagination().offset;
		app.readers.session.scrolling.offset = first;
		assert!(app.ebook_turn(true));
		assert!(app.readers.session.scrolling.offset > first);
		assert!(!app.readers.session.scroll_animating());
		let after = app.readers.session.scrolling.offset;
		assert!(app.ebook_turn(false));
		assert!(app.readers.session.scrolling.offset < after);
		assert_eq!(app.readers.session.scrolling.offset, first);
	}

	#[test]
	fn repeated_turns_reach_the_bottom_of_the_document() {
		let mut app = app_with(&"word ".repeat(4_000), 300.0);
		app.preferences.values.ebook_mode = true;
		app.ebook_settle();
		let mut turns = 0;
		while app.ebook_turn(true) {
			turns += 1;
			assert!(turns < 1_000, "page turns must terminate");
		}
		let limit = app
			.readers
			.session
			.display
			.snapshot
			.scroll_limit(app.viewport());
		assert!(
			app.readers.session.scrolling.offset >= limit - 0.5,
			"last page reaches the document end: {} of {}",
			app.readers.session.scrolling.offset,
			limit
		);
	}

	#[test]
	fn paging_stops_at_the_two_ends_without_moving() {
		let mut app = app_with("Short text.", 400.0);
		app.preferences.values.ebook_mode = true;
		assert!(!app.ebook_turn(true));
		assert!(!app.ebook_turn(false));
		assert_eq!(app.readers.session.scrolling.offset, 0.0);
	}

	#[test]
	fn continuous_mode_keeps_the_ordinary_scroll_path() {
		let mut app = app_with(&"word ".repeat(4_000), 400.0);
		assert!(!app.ebook_turn(true));
		assert!(!app.ebook_turn(false));
	}
}
