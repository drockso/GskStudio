use super::*;
use crate::mcp::Event as E;
use iced::widget::column;

fn step(n: &'static str, text: &'static str) -> El<'static> {
    row![badge(n, VIOLET, TINT), txt(tr(text), 14., INK).width(Fill)]
        .align_y(Center)
        .spacing(12)
        .into()
}
impl Studio {
    pub(super) fn mcp_view(&self) -> El<'_> {
        let p = &self.mcp;
        let on = p.active();
        let msg = Msg::Mcp;
        let (label, fg, bg) = if on {
            (tr("Запущен"), GREEN, color!(0xd6f6eb))
        } else {
            (tr("Выключен"), SUB, SOFT)
        };
        let header=container(row![
 tile("mcp",50.,color!(0xd2caff),color!(0x363964)),
 column![bold("Model Context Protocol",19.,WHITE),
 txt(tr("ИИ работает в отдельном сеансе. Ваши вкладки и редактор остаются на месте. Файлы на ПК и станке общие."),14.,color!(0xe1e6fa)).width(Fill)].spacing(7).width(Fill),
 badge(label,fg,bg)].spacing(16).align_y(Center)).padding(20).width(Fill).style(fill(color!(0x192341),16.));
        let port: El = if on {
            container(txt(&p.port[..], 15., INK).font(rows::MONO))
                .padding([11, 14])
                .style(fill(SOFT, 8.))
                .into()
        } else {
            field("8765", &p.port, |s| Msg::Mcp(E::Port(s)))
                .on_submit(msg(E::Toggle))
                .width(94)
                .into()
        };
        let controls = row![
            icon("shield", 19., GREEN),
            bold(tr("Только этот компьютер"), 14., INK),
            space::horizontal(),
            txt(tr("Порт"), 14., SUB),
            port,
            action(
                if on {
                    tr("Выключить")
                } else {
                    tr("Включить")
                },
                if on { "pause" } else { "pulse" },
                !on,
                msg(E::Toggle)
            )
        ]
        .align_y(Center)
        .spacing(12);
        let permission = |enabled, label: &'static str| {
            iced::widget::toggler(enabled)
                .text_shaping(iced::advanced::text::Shaping::Advanced)
                .label(label)
                .size(24).spacing(12).text_size(14)
                .style(|theme,status| {
                    use iced::widget::toggler::{self,Status};
                    let mut style=toggler::default(theme,status);
                    style.background=match status {
                        Status::Hovered{is_toggled:true}=>VIOLET,
                        Status::Active{is_toggled:true}=>PURPLE,
                        Status::Hovered{..}=>SUB,
                        _=>color!(0x768299),
                    }.into();
                    style.foreground=WHITE.into();
                    style
                })
        };
        let mut conn = column![
            controls,
            line(LINE_COLOR),
            permission(self.lib.mcp_cnc_write, tr("Разрешить ИИ изменять файлы и выбирать УП на станке"))
                .on_toggle(|v|Msg::Mcp(E::AllowWrite(v))),
            txt(if self.lib.mcp_cnc_write{tr("ИИ может подтвердить отправку, замену, удаление файлов и выбор УП без запуска цикла.")}else{tr("ИИ может читать файлы со станка и редактировать локальные копии. Изменение файлов на станке и выбор УП запрещены.")},13.,if self.lib.mcp_cnc_write{AMBER}else{SUB}),
            line(LINE_COLOR),
            permission(self.lib.mcp_data_write, tr("Разрешить ИИ изменять параметры ЧПУ"))
                .on_toggle(|v|Msg::Mcp(E::AllowData(v))),
            txt(tr("Макропеременные, параметры, коррекции и компенсация шага. Требуется отдельное подтверждение MCP."),13.,if self.lib.mcp_data_write { AMBER } else { SUB }),
            txt(tr("Для отправки системных файлов NCDATA нужны оба разрешения."),13.,SUB),
            line(LINE_COLOR),
            permission(self.lib.mcp_plc_write, tr("Разрешить ИИ изменять биты PLC"))
                .on_toggle(|v|Msg::Mcp(E::AllowPlc(v))),
            txt(tr("Только K0010–K0079. ИИ может самостоятельно подтвердить запись через MCP."),13.,if self.lib.mcp_plc_write { AMBER } else { SUB }),
            line(LINE_COLOR),
            row![
                container(txt(p.url(), 15., VIOLET).font(rows::MONO))
                    .padding(12)
                    .width(Fill)
                    .style(fill(TINT, 9.)),
                action(tr("Скопировать адрес"), "copy", false, msg(E::CopyUrl)).on_press_maybe(
                    p.port
                        .parse::<u16>()
                        .is_ok_and(|v| v > 0)
                        .then_some(msg(E::CopyUrl))
                )
            ]
            .spacing(10)
            .align_y(Center)
        ]
        .spacing(13);
        if on {
            conn = conn.push(
                row![
                    action(tr("Ключ доступа"), "copy", false, msg(E::CopyKey)),
                    action(tr("Сменить ключ"), "refresh", false, msg(E::Rotate)),
                    space::horizontal(),
                    action(tr("Конфигурация Codex"), "copy", true, msg(E::CopyCodex))
                ]
                .spacing(8)
                .align_y(Center),
            );
            conn = conn.push(
                row![
                    txt(format!("{}   {}", tr("Вызовы"), p.count), 13., SUB),
                    txt(&p.last[..], 13., INK).font(rows::MONO),
                    space::horizontal(),
                    bold(&p.note[..], 13., GREEN)
                ]
                .spacing(12),
            )
        } else {
            conn=conn.push(row![txt(tr("Включите сервер, чтобы скопировать ключ. Studio запомнит порт и состояние запуска."),13.,SUB).width(Fill),bold(&p.note[..],13.,GREEN)].spacing(8))
        }
        if !p.error.is_empty() {
            conn = conn.push(txt(&p.error[..], 14., RED))
        }
        let guide=column![
 row![tile("settings",31.,VIOLET,TINT),bold(tr("Как подключить"),17.,INK),space::horizontal(),badge("MCP v2  ·  Streamable HTTP",VIOLET,TINT)].align_y(Center).spacing(10),
 step("1","В клиенте добавьте MCP-сервер с транспортом Streamable HTTP и вставьте адрес. Оставьте Studio открытой."),
 step("2","Скопируйте ключ и добавьте заголовок Authorization. После Bearer поставьте пробел и вставьте ключ."),
 step("3","Для Codex вместо ручной настройки вставьте скопированную конфигурацию в %USERPROFILE%\\.codex\\config.toml и перезапустите клиент."),
 step("4","Попросите модель вызвать capabilities. Для старых клиентов добавьте /v1 к адресу."),
 line(LINE_COLOR),
 row![icon("warn",18.,AMBER),txt(tr("Ключ и конфигурация дают доступ к файлам и ЧПУ. Не публикуйте ключ. После его смены обновите клиент."),13.,AMBER).width(Fill)].spacing(10)
 ].spacing(12);
        list(
            column![
                header,
                container(conn).padding(18).width(Fill).style(card),
                container(guide).padding(18).width(Fill).style(card)
            ]
            .spacing(14)
            .padding(2),
        )
        .into()
    }
}
