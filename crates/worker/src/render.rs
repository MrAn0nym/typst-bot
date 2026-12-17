use std::io::Cursor;

use protocol::Rendered;
use typst::layout::{Axis, Size};

use crate::diagnostic::format_diagnostics;
use crate::sandbox::Sandbox;

const DESIRED_RESOLUTION: f64 = 1000.0;
const MAX_SIZE: f64 = 10000.0;
const MAX_PIXELS_PER_POINT: f64 = 5.0;

#[derive(Debug, thiserror::Error)]
#[error(
	"rendered output was too big: the {axis:?} axis was {size} pt but the maximum is {MAX_SIZE}"
)]
pub struct TooBig {
	size: f64,
	axis: Axis,
}

fn determine_pixels_per_point(size: Size) -> Result<f64, TooBig> {
	// We want to truncate.
	#![allow(clippy::cast_possible_truncation)]

	let x = size.x.to_pt();
	let y = size.y.to_pt();

	if x > MAX_SIZE {
		Err(TooBig {
			size: x,
			axis: Axis::X,
		})
	} else if y > MAX_SIZE {
		Err(TooBig {
			size: y,
			axis: Axis::Y,
		})
	} else {
		let area = x * y;
		let nominal = DESIRED_RESOLUTION / area.sqrt();
		Ok(nominal.min(MAX_PIXELS_PER_POINT))
	}
}

fn to_string(v: impl ToString) -> String {
	v.to_string()
}

const PAGE_LIMIT: usize = 5;
const BYTES_LIMIT: usize = 25 * 1024 * 1024;

pub fn render(sandbox: &Sandbox, source: String) -> Result<Rendered, String> {
	let world = sandbox.with_source(source);

	let document = typst::compile::<typst_layout::PagedDocument>(&world);
	let warnings = document.warnings;
	let document = document
		.output
		.map_err(|diags| format_diagnostics(&world, &diags))?;

	let mut total_attachment_size = 0;

	let images = document
		.pages()
		.iter()
		.take(PAGE_LIMIT)
		.map(|page| {
			let pixel_per_pt = determine_pixels_per_point(page.frame.size()).map_err(to_string)?;
			let opts = typst_render::RenderOptions {
				pixel_per_pt: pixel_per_pt.into(),
				render_bleed: false,
			};
			let pixmap = typst_render::render(page, &opts);

			let mut writer = Cursor::new(Vec::new());

			// The unwrap will never fail since `Vec`'s `Write` implementation is infallible.
			image::write_buffer_with_format(
				&mut writer,
				bytemuck::cast_slice(pixmap.pixels()),
				pixmap.width(),
				pixmap.height(),
				image::ColorType::Rgba8,
				image::ImageFormat::Png,
			)
			.unwrap();

			Ok(writer.into_inner())
		})
		.take_while(|image| {
			if let Ok(image) = image {
				total_attachment_size += image.len();
				total_attachment_size <= BYTES_LIMIT
			} else {
				true
			}
		})
		.collect::<Result<Vec<_>, String>>()?;

	let more_pages = document.pages().len() - images.len();

	Ok(Rendered {
		images,
		more_pages,
		warnings: format_diagnostics(&world, &warnings),
	})
}

#[cfg(test)]
mod tests {
	use super::render;
	use crate::sandbox::Sandbox;

	#[test]
	fn page_without_fill_renders_with_transparent_background() {
		let previous_cache_directory = std::env::var_os("CACHE_DIRECTORY");
		std::env::set_var("CACHE_DIRECTORY", std::env::temp_dir());
		let sandbox = Sandbox::new();
		if let Some(cache_directory) = previous_cache_directory {
			std::env::set_var("CACHE_DIRECTORY", cache_directory);
		} else {
			std::env::remove_var("CACHE_DIRECTORY");
		}

		let rendered = render(
			&sandbox,
			"#set page(width: 20pt, height: 20pt, margin: 0pt, fill: none)\n\
			 #rect(width: 5pt, height: 5pt, fill: black)"
				.to_owned(),
		)
		.unwrap();
		let image = image::load_from_memory(&rendered.images[0])
			.unwrap()
			.to_rgba8();

		assert_eq!(image.get_pixel(image.width() - 1, image.height() - 1)[3], 0);
		assert!(image.get_pixel(0, 0)[3] > 0);
	}
}
