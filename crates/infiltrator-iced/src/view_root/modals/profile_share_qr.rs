//! The profile QR share overlay.
//!
//! The matrix is already projected by `infiltrator-presentation`; this view
//! only paints its modules. It never encodes the subscription URL itself.

use super::card::{modal_backdrop, modal_card};
use crate::state::AppState;
use crate::state::profiles::ProfileShareDialogState;
use crate::types::message::bus::Message;
use crate::types::message::profile_page_intent::ProfilePageIntent;
use crate::view::component_forms::style_ghost;
use crate::view::theme;
use crate::view::theme::tokens;
use iced::widget::{Space, button, canvas, column, container};
use iced::{Element, Length, Point, Rectangle, Renderer, Size, Theme, mouse};
use infiltrator_presentation::profile_share_projection::QrMatrix;
use infiltrator_shared::locales::{Lang, Localizer};

pub fn modal(state: &AppState) -> Element<'_, Message> {
    let lang = Lang(&state.shell.lang);
    let content = match &state.profile.share_qr {
        ProfileShareDialogState::Closed => column![],
        ProfileShareDialogState::Failed(_) => column![
            theme::role_body_text(lang.tr("profiles_share_qr_title")),
            theme::role_body_text(lang.tr("profiles_share_qr_unavailable")),
        ]
        .spacing(12),
        ProfileShareDialogState::Open(projection) => column![
            theme::role_body_text(lang.tr("profiles_share_qr_title")),
            theme::role_body_text(projection.profile_name.clone()),
            container(
                canvas::Canvas::new(QrCanvas {
                    matrix: projection.matrix.clone(),
                })
                .width(Length::Fixed(280.0))
                .height(Length::Fixed(280.0)),
            )
            .center_x(Length::Fill),
            theme::role_body_text(lang.tr("profiles_share_qr_hint")),
        ]
        .spacing(12),
    };
    let content = column![
        content,
        Space::new().height(Length::Fixed(4.0)),
        button(theme::role_body_text(lang.tr("profiles_share_qr_close")))
            .style(style_ghost)
            .on_press(Message::ProfilePage(ProfilePageIntent::CloseShareQr)),
    ]
    .spacing(8);
    modal_backdrop(container(modal_card(content.into(), 420.0)).into())
}

struct QrCanvas {
    matrix: QrMatrix,
}

impl canvas::Program<Message> for QrCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let tk = tokens(theme);
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let background = canvas::Path::rectangle(Point::ORIGIN, bounds.size());
        frame.fill(&background, tk.card_bg);
        if self.matrix.width == 0 {
            return vec![frame.into_geometry()];
        }

        let side = bounds.width.min(bounds.height);
        let cell = side / self.matrix.width as f32;
        let origin_x = (bounds.width - cell * self.matrix.width as f32) / 2.0;
        let origin_y = (bounds.height - cell * self.matrix.width as f32) / 2.0;
        for row in 0..self.matrix.width {
            for column in 0..self.matrix.width {
                if !self.matrix.is_dark(column, row) {
                    continue;
                }
                let module = canvas::Path::rectangle(
                    Point::new(
                        origin_x + column as f32 * cell,
                        origin_y + row as f32 * cell,
                    ),
                    Size::new(cell + 0.25, cell + 0.25),
                );
                frame.fill(&module, tk.text_primary);
            }
        }
        vec![frame.into_geometry()]
    }
}
