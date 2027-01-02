use super::*;
use windows::{
    core::{factory, Result, HSTRING},
    Foundation::TypedEventHandler,
    Media::*,
    Storage::Streams::*,
    Win32::System::WinRT::*,
};
pub enum Event {
    Pause(bool),
    Art(Vec<u8>),
}
pub fn start(h: HWND, title: String, detail: String, commands: deck::Commands) -> Sender<Event> {
    let hwnd = h as usize;
    let (tx, rx) = channel();
    thread::spawn(move || unsafe {
        if RoInitialize(RO_INIT_MULTITHREADED).is_ok() {
            let _ = run(hwnd, title, detail, commands, rx);
            RoUninitialize();
        }
    });
    tx
}
fn thumbnail(bytes: &[u8]) -> Result<RandomAccessStreamReference> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(bytes)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    RandomAccessStreamReference::CreateFromStream(&stream)
}
unsafe fn run(
    hwnd: usize,
    title: String,
    detail: String,
    commands: deck::Commands,
    rx: Receiver<Event>,
) -> Result<()> {
    let interop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
    let c: SystemMediaTransportControls =
        interop.GetForWindow(windows::Win32::Foundation::HWND(hwnd as _))?;
    let display = c.DisplayUpdater()?;
    display.ClearAll()?;
    display.SetType(MediaPlaybackType::Video)?;
    display.VideoProperties()?.SetTitle(&HSTRING::from(title))?;
    display
        .VideoProperties()?
        .SetSubtitle(&HSTRING::from(detail))?;
    display.Update()?;
    c.SetIsPlayEnabled(true)?;
    c.SetIsPauseEnabled(true)?;
    c.SetIsFastForwardEnabled(true)?;
    c.SetIsRewindEnabled(true)?;
    let handler = TypedEventHandler::<
        SystemMediaTransportControls,
        SystemMediaTransportControlsButtonPressedEventArgs,
    >::new(move |_, args| {
        use SystemMediaTransportControlsButton as B;
        if let Some(a) = args.as_ref() {
            let command = match a.Button()? {
                B::Play => "set pause no",
                B::Pause => "set pause yes",
                B::FastForward => "seek 10",
                B::Rewind => "seek -10",
                _ => return Ok(()),
            };
            let _ = commands.send(command.into());
        }
        Ok(())
    });
    let token = c.ButtonPressed(&handler)?;
    let _ = c.SetIsEnabled(true);
    for e in rx {
        match e {
            Event::Pause(p) => {
                let _ = c.SetPlaybackStatus(if p {
                    MediaPlaybackStatus::Paused
                } else {
                    MediaPlaybackStatus::Playing
                });
            }
            Event::Art(b) => {
                if let Ok(pic) = thumbnail(&b) {
                    let _ = display.SetThumbnail(&pic);
                    let _ = display.Update();
                }
            }
        }
    }
    let _ = c.RemoveButtonPressed(token);
    let _ = c.SetPlaybackStatus(MediaPlaybackStatus::Stopped);
    let _ = display.ClearAll();
    let _ = display.Update();
    c.SetIsEnabled(false)
}
