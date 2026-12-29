//! The Linux desktop reads Rate to advance its clock between position updates.
use super::*;
use async_channel::Receiver;
use async_io::Timer;
use futures_lite::future;
use mpris_server::{Metadata, PlaybackStatus, Player, Time, TrackId, zbus};
use std::rc::Rc;

pub(super) fn run(
    press: impl Fn(Press) + Send + 'static,
    messages: &Receiver<Message>,
) -> Result<(), Box<dyn std::error::Error>> {
    async_io::block_on(async {
        let name = format!("girabrani.instance{}", std::process::id());
        let player = Player::builder(&name)
            .identity("Girabrani")
            .can_play(true)
            .can_pause(true)
            .can_go_next(true)
            .can_go_previous(true)
            .can_seek(true)
            .minimum_rate(0.5)
            .maximum_rate(2.)
            .build()
            .await?;
        connect(&player, press);
        future::or(
            async {
                player.run().await;
                Ok(())
            },
            publish(&player, messages),
        )
        .await
    })?;
    Ok(())
}

fn connect(player: &Player, press: impl Fn(Press) + 'static) {
    let press = Rc::new(press);
    let button = |command| {
        let press = press.clone();
        move |_: &Player| press(command)
    };
    player.connect_play(button(Press::Play));
    player.connect_pause(button(Press::Pause));
    player.connect_stop(button(Press::Pause));
    player.connect_play_pause(button(Press::Toggle));
    player.connect_next(button(Press::Skip(Step::Next)));
    player.connect_previous(button(Press::Skip(Step::Previous)));
    let seek = press.clone();
    player.connect_seek(move |_, offset| seek(Press::SeekBy(offset.as_millis())));
    let jump = press.clone();
    player.connect_set_position(move |player, id, position| {
        let meta = player.metadata();
        if meta.trackid().as_ref() == Some(id)
            && position >= Time::ZERO
            && meta.length().is_none_or(|length| position <= length)
            && let Ok(ms) = position.as_millis().try_into()
        {
            jump(Press::SeekTo(ms));
        }
    });
    player.connect_set_rate(move |player, rate| {
        if rate == 0. {
            press(Press::Pause);
        } else if rate.is_finite() {
            let rate = rate.clamp(player.minimum_rate(), player.maximum_rate());
            press(Press::Speed((rate * 100.).round() as u32));
        }
    });
}

async fn publish(player: &Player, messages: &Receiver<Message>) -> zbus::Result<()> {
    let mut _current_cover = None;
    let mut track = 0_u64;
    let mut clock: Option<(Playback, Instant)> = None;
    loop {
        let received = async { messages.recv().await.map(Some) };
        let message = if let Some((playback, at)) = clock.filter(|(p, _)| p.active) {
            // Refresh Position for new clients. Existing clients extrapolate
            // from Rate, so these ticks must not emit Seeked.
            future::or(received, async {
                Timer::after(Duration::from_secs(1)).await;
                player.set_position(position(playback, at));
                Ok(None)
            })
            .await
        } else {
            received.await
        };
        let Ok(message) = message else { break };
        match message {
            Some(Message::Song(song)) => {
                track += 1;
                let id = TrackId::try_from(format!("/girabrani/track/{track}"))?;
                let mut metadata = Metadata::builder()
                    .trackid(id)
                    .title(song.title)
                    .artist([song.artist])
                    .length(Time::from_millis(song.duration_ms.into()));
                if let Some(album) = song.album {
                    metadata = metadata.album(album);
                }
                let next = (song.cover)().and_then(|png| artwork(&png));
                if let Some((_, url)) = &next {
                    metadata = metadata.art_url(url.clone());
                }
                player.set_metadata(metadata.build()).await?;
                _current_cover = next;
                clock = None;
            }
            Some(Message::Playback(playback, at)) => {
                let now = position(playback, at);
                let jumped = clock.is_some_and(|(old, start)| {
                    position(old, start).as_millis().abs_diff(now.as_millis()) > 100
                });
                clock = Some((playback, at));
                player.set_position(now);
                player.set_rate(f64::from(playback.speed) / 100.).await?;
                player
                    .set_playback_status(if playback.active {
                        PlaybackStatus::Playing
                    } else {
                        PlaybackStatus::Paused
                    })
                    .await?;
                if jumped {
                    player.seeked(now).await?;
                }
            }
            None => continue,
        }
    }
    Ok(())
}

fn position(playback: Playback, at: Instant) -> Time {
    Time::from_micros(playback.position(at.elapsed()).as_micros() as i64)
}
