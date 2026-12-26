# Leaving Synapse

How to stop using Razer Synapse with a Basilisk V3 X HyperSpeed, what you lose, and what Synapse leaves on the
computer. Steps 1 to 3 are all most people need.

## What changes

Your settings are in the mouse and stay there. What stops is the work Synapse did itself while it ran:

- **The DPI button behind the wheel** does nothing any more as it ships: Synapse switched the stages, not the mouse.
  Give it another job in Myelin Mouse (step 3), and switch stages in its window.
- **Holding the HyperShift button** may no longer give the other buttons a second job. Whether the mouse can do that
  alone is not known yet.
- **Profiles that follow the game, macros, and buttons that start programs** end. Myelin Mouse does not have
  them yet.
- **Lighting synced with games** ends.

## Steps

1. **Open Synapse one last time** and note anything you want to keep. If a button does something only Synapse can do,
   decide what it should do instead.
2. **Uninstall Razer Synapse** in Windows' Settings, under Apps, with everything else of Razer's you do not use.
   Restart the computer.
3. **Open Myelin Mouse.** Look at Buttons first: a button shown as "Set by other software" holds a job that the program
   does not know. Choose another for it.

You can also try Myelin Mouse before uninstalling anything: close Synapse, from its icon in the tray too, and open
Myelin Mouse. While Synapse runs, Myelin Mouse says so and sends nothing to the mouse.

## What is left behind

Synapse installs Razer's own drivers. Razer's uninstaller takes nearly all of them with it: in our trial 11 of 12, and
the mouse went over to Windows' own drivers at once. Myelin Mouse was tried through the receiver and over Bluetooth, with
Razer's drivers and with none of them, and works the same.

**Two things may still surprise you:**

- **Windows may bring Razer packages back** by itself, as it does with the drivers of any device it knows. In our
  trial two came back overnight. Neither ran a driver of Razer's.
- **Razer's Synapse installer may open** when the mouse first connects over Bluetooth: one of those two packages
  carries it. Close it. In our trial nothing had been installed.

## If you want every driver gone

This is not needed for Myelin Mouse to work. The project's source code has a script that lists, saves, removes and puts
back Razer's driver packages. It reads the answers of a Windows tool in English, so on a Windows in another language it
finds nothing and changes nothing.

In PowerShell opened as administrator, in the source code's folder:

```powershell
powershell -ExecutionPolicy Bypass -File tools\razer-drivers.ps1 -List
powershell -ExecutionPolicy Bypass -File tools\razer-drivers.ps1 -Backup
powershell -ExecutionPolicy Bypass -File tools\razer-drivers.ps1 -Remove
```

`-Backup` saves them in `Razer driver backup` in your user folder, and `-Remove` does nothing without that backup.
Restart the computer afterwards. If you ever want them back, use `-Restore` and restart. **It removes the drivers of
every Razer device, not only the mouse's**: do not remove them if you have a Razer keyboard or headset set up with
Synapse.
