#Requires -Version 5.1
<#
.SYNOPSIS
    Agent Launcher — lanza N CLIs de Claude/Gemini/Codex en ventanas paralelas.

.DESCRIPTION
    Wizard GUI inspirado en GhostShell. No compila nada, no toca Warp.
    Detecta el terminal disponible (Warp > Windows Terminal > cmd) y abre
    N ventanas, cada una con su agente CLI corriendo en el cwd elegido.

.NOTES
    Sin dependencias externas: solo PowerShell 5.1+ y Windows 10/11.
    Si te bloquea la execution policy:
        powershell -ExecutionPolicy Bypass -File .\launcher.ps1
#>

Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
[System.Windows.Forms.Application]::EnableVisualStyles()

# =================================================================
# Detección del terminal a usar
# =================================================================

function Find-PreferredTerminal {
    $candidates = @(
        @{ Kind = 'warp'; Path = "$env:LOCALAPPDATA\Programs\Warp\Warp.exe" }
        @{ Kind = 'warp'; Path = "$env:LOCALAPPDATA\Programs\warp\warp.exe" }
        @{ Kind = 'warp'; Path = "$env:ProgramFiles\Warp\Warp.exe" }
    )
    foreach ($c in $candidates) {
        if (Test-Path $c.Path) { return $c }
    }
    $wt = (Get-Command wt -ErrorAction SilentlyContinue)
    if ($wt) { return @{ Kind = 'wt'; Path = $wt.Source } }
    return @{ Kind = 'cmd'; Path = "$env:WINDIR\System32\cmd.exe" }
}

# =================================================================
# Construcción del comando del agente por provider
# =================================================================

function Build-AgentCommand {
    param([string]$Provider, [string]$ExtraFlags)
    $base = switch ($Provider) {
        'Claude' { 'claude' }
        'Gemini' { 'gemini' }
        'Codex'  { 'codex' }
        default  { 'claude' }
    }
    if ($ExtraFlags) { return "$base $ExtraFlags" }
    return $base
}

# =================================================================
# Lanzar una ventana con un agente dentro
# =================================================================

function Start-AgentWindow {
    param(
        [string]$Cwd,
        [string]$CliCommand,
        [string]$Title,
        [hashtable]$Terminal
    )

    switch ($Terminal.Kind) {
        'warp' {
            # Warp no acepta un comando inicial por CLI estándar — abre la ventana
            # en el cwd y deja que el usuario invoque el agente desde el prompt.
            # Si quieres autoejecutar el agente, cambia a Windows Terminal.
            Start-Process -FilePath $Terminal.Path -WorkingDirectory $Cwd
        }
        'wt' {
            # Windows Terminal soporta `new-tab -d <dir> <command>` para arrancar
            # con un comando ya corriendo. Cada llamada abre una ventana nueva.
            $argList = @(
                'new-tab',
                '--title', "`"$Title`"",
                '-d', "`"$Cwd`"",
                'cmd', '/K', $CliCommand
            )
            Start-Process -FilePath $Terminal.Path -ArgumentList ($argList -join ' ') -WindowStyle Normal
        }
        'cmd' {
            $payload = "cd /D `"$Cwd`" && title $Title && $CliCommand"
            Start-Process -FilePath $Terminal.Path -ArgumentList "/K `"$payload`"" -WindowStyle Normal
        }
    }
}

# =================================================================
# UI: paleta de colores estilo GhostShell
# =================================================================

$BgColor       = [System.Drawing.Color]::FromArgb(28, 16, 24)
$PanelColor    = [System.Drawing.Color]::FromArgb(45, 24, 36)
$AccentColor   = [System.Drawing.Color]::FromArgb(229, 62, 80)
$AccentText    = [System.Drawing.Color]::White
$TextColor     = [System.Drawing.Color]::FromArgb(220, 220, 220)
$MutedColor    = [System.Drawing.Color]::FromArgb(140, 130, 135)
$BorderColor   = [System.Drawing.Color]::FromArgb(70, 40, 55)

function New-StyledButton {
    param([string]$Text, [bool]$Primary = $false)
    $btn = New-Object System.Windows.Forms.Button
    $btn.Text = $Text
    $btn.FlatStyle = 'Flat'
    $btn.FlatAppearance.BorderSize = 1
    $btn.Cursor = [System.Windows.Forms.Cursors]::Hand
    if ($Primary) {
        $btn.BackColor = $AccentColor
        $btn.ForeColor = $AccentText
        $btn.FlatAppearance.BorderColor = $AccentColor
        $btn.Font = New-Object System.Drawing.Font('Segoe UI', 10, [System.Drawing.FontStyle]::Bold)
    } else {
        $btn.BackColor = $PanelColor
        $btn.ForeColor = $TextColor
        $btn.FlatAppearance.BorderColor = $BorderColor
        $btn.Font = New-Object System.Drawing.Font('Segoe UI', 9)
    }
    return $btn
}

# =================================================================
# Form principal
# =================================================================

$form = New-Object System.Windows.Forms.Form
$form.Text = 'Agent Launcher'
$form.Size = New-Object System.Drawing.Size(720, 760)
$form.StartPosition = 'CenterScreen'
$form.BackColor = $BgColor
$form.ForeColor = $TextColor
$form.Font = New-Object System.Drawing.Font('Segoe UI', 9)
$form.FormBorderStyle = 'FixedSingle'
$form.MaximizeBox = $false

# Título
$titleLabel = New-Object System.Windows.Forms.Label
$titleLabel.Text = 'Configure Launch'
$titleLabel.Font = New-Object System.Drawing.Font('Segoe UI', 18, [System.Drawing.FontStyle]::Bold)
$titleLabel.ForeColor = [System.Drawing.Color]::White
$titleLabel.Location = New-Object System.Drawing.Point(40, 22)
$titleLabel.Size = New-Object System.Drawing.Size(640, 32)
$titleLabel.TextAlign = 'MiddleCenter'
$form.Controls.Add($titleLabel)

$subtitleLabel = New-Object System.Windows.Forms.Label
$subtitleLabel.Text = 'Select directory, layout and agents.'
$subtitleLabel.Font = New-Object System.Drawing.Font('Segoe UI', 9)
$subtitleLabel.ForeColor = $MutedColor
$subtitleLabel.Location = New-Object System.Drawing.Point(40, 56)
$subtitleLabel.Size = New-Object System.Drawing.Size(640, 22)
$subtitleLabel.TextAlign = 'MiddleCenter'
$form.Controls.Add($subtitleLabel)

# --- Working directory ---
$dirLabel = New-Object System.Windows.Forms.Label
$dirLabel.Text = 'WORKING DIRECTORY'
$dirLabel.Font = New-Object System.Drawing.Font('Segoe UI', 8, [System.Drawing.FontStyle]::Bold)
$dirLabel.ForeColor = $MutedColor
$dirLabel.Location = New-Object System.Drawing.Point(40, 100)
$dirLabel.Size = New-Object System.Drawing.Size(200, 16)
$form.Controls.Add($dirLabel)

$dirPanel = New-Object System.Windows.Forms.Panel
$dirPanel.Location = New-Object System.Drawing.Point(40, 120)
$dirPanel.Size = New-Object System.Drawing.Size(640, 38)
$dirPanel.BackColor = $PanelColor
$form.Controls.Add($dirPanel)

$dirBox = New-Object System.Windows.Forms.TextBox
$dirBox.BorderStyle = 'None'
$dirBox.BackColor = $PanelColor
$dirBox.ForeColor = $TextColor
$dirBox.Font = New-Object System.Drawing.Font('Consolas', 10)
$dirBox.Location = New-Object System.Drawing.Point(12, 12)
$dirBox.Size = New-Object System.Drawing.Size(520, 22)
$dirBox.Text = (Get-Location).Path
$dirPanel.Controls.Add($dirBox)

$browseBtn = New-StyledButton -Text 'BROWSE'
$browseBtn.Location = New-Object System.Drawing.Point(540, 4)
$browseBtn.Size = New-Object System.Drawing.Size(90, 30)
$browseBtn.Add_Click({
    $dlg = New-Object System.Windows.Forms.FolderBrowserDialog
    $dlg.Description = 'Select working directory'
    if ($dirBox.Text -and (Test-Path $dirBox.Text)) {
        $dlg.SelectedPath = $dirBox.Text
    }
    if ($dlg.ShowDialog() -eq 'OK') {
        $dirBox.Text = $dlg.SelectedPath
    }
})
$dirPanel.Controls.Add($browseBtn)

# --- Layout templates ---
$layoutLabel = New-Object System.Windows.Forms.Label
$layoutLabel.Text = 'LAYOUT TEMPLATES'
$layoutLabel.Font = New-Object System.Drawing.Font('Segoe UI', 8, [System.Drawing.FontStyle]::Bold)
$layoutLabel.ForeColor = $MutedColor
$layoutLabel.Location = New-Object System.Drawing.Point(40, 180)
$layoutLabel.Size = New-Object System.Drawing.Size(200, 16)
$form.Controls.Add($layoutLabel)

$layouts = @(
    @{ Label = 'SINGLE'      ; Count = 1 }
    @{ Label = '2 SESSIONS'  ; Count = 2 }
    @{ Label = '4 SESSIONS'  ; Count = 4 }
    @{ Label = '6 SESSIONS'  ; Count = 6 }
    @{ Label = '8 SESSIONS'  ; Count = 8 }
    @{ Label = '10 SESSIONS' ; Count = 10 }
    @{ Label = '12 SESSIONS' ; Count = 12 }
    @{ Label = '14 SESSIONS' ; Count = 14 }
    @{ Label = '16 SESSIONS' ; Count = 16 }
)

$layoutButtons = @{}
$script:selectedLayout = 1

for ($i = 0; $i -lt $layouts.Count; $i++) {
    $row = [int]([math]::Floor($i / 3))
    $col = $i % 3
    $x = 40 + $col * 215
    $y = 205 + $row * 75

    $entry = $layouts[$i]
    $btn = New-Object System.Windows.Forms.Button
    $btn.Text = $entry.Label
    $btn.Tag = $entry.Count
    $btn.FlatStyle = 'Flat'
    $btn.FlatAppearance.BorderSize = 2
    $btn.FlatAppearance.BorderColor = $BorderColor
    $btn.BackColor = $PanelColor
    $btn.ForeColor = $TextColor
    $btn.Font = New-Object System.Drawing.Font('Segoe UI', 9, [System.Drawing.FontStyle]::Bold)
    $btn.Location = New-Object System.Drawing.Point($x, $y)
    $btn.Size = New-Object System.Drawing.Size(200, 65)
    $btn.Cursor = [System.Windows.Forms.Cursors]::Hand
    $btn.Add_Click({
        $script:selectedLayout = $this.Tag
        foreach ($k in $layoutButtons.Keys) {
            $layoutButtons[$k].BackColor = $PanelColor
            $layoutButtons[$k].FlatAppearance.BorderColor = $BorderColor
            $layoutButtons[$k].ForeColor = $TextColor
        }
        $this.BackColor = $AccentColor
        $this.FlatAppearance.BorderColor = $AccentColor
        $this.ForeColor = $AccentText
    }.GetNewClosure())
    $form.Controls.Add($btn)
    $layoutButtons[$entry.Count] = $btn
}

# Marca SINGLE como seleccionado al inicio
$layoutButtons[1].BackColor = $AccentColor
$layoutButtons[1].FlatAppearance.BorderColor = $AccentColor
$layoutButtons[1].ForeColor = $AccentText

# --- Provider ---
$providerLabel = New-Object System.Windows.Forms.Label
$providerLabel.Text = 'AGENT CLI (applied to every session)'
$providerLabel.Font = New-Object System.Drawing.Font('Segoe UI', 8, [System.Drawing.FontStyle]::Bold)
$providerLabel.ForeColor = $MutedColor
$providerLabel.Location = New-Object System.Drawing.Point(40, 450)
$providerLabel.Size = New-Object System.Drawing.Size(400, 16)
$form.Controls.Add($providerLabel)

$providerCombo = New-Object System.Windows.Forms.ComboBox
$providerCombo.DropDownStyle = 'DropDownList'
$providerCombo.FlatStyle = 'Flat'
$providerCombo.BackColor = $PanelColor
$providerCombo.ForeColor = $TextColor
$providerCombo.Font = New-Object System.Drawing.Font('Segoe UI', 10)
$providerCombo.Location = New-Object System.Drawing.Point(40, 470)
$providerCombo.Size = New-Object System.Drawing.Size(300, 30)
[void]$providerCombo.Items.AddRange(@('Claude', 'Gemini', 'Codex'))
$providerCombo.SelectedIndex = 0
$form.Controls.Add($providerCombo)

# --- Extra flags ---
$flagsLabel = New-Object System.Windows.Forms.Label
$flagsLabel.Text = 'EXTRA CLI FLAGS (optional)'
$flagsLabel.Font = New-Object System.Drawing.Font('Segoe UI', 8, [System.Drawing.FontStyle]::Bold)
$flagsLabel.ForeColor = $MutedColor
$flagsLabel.Location = New-Object System.Drawing.Point(360, 450)
$flagsLabel.Size = New-Object System.Drawing.Size(320, 16)
$form.Controls.Add($flagsLabel)

$flagsBox = New-Object System.Windows.Forms.TextBox
$flagsBox.BorderStyle = 'FixedSingle'
$flagsBox.BackColor = $PanelColor
$flagsBox.ForeColor = $TextColor
$flagsBox.Font = New-Object System.Drawing.Font('Consolas', 10)
$flagsBox.Location = New-Object System.Drawing.Point(360, 470)
$flagsBox.Size = New-Object System.Drawing.Size(320, 30)
$flagsBox.Text = ''
$form.Controls.Add($flagsBox)

# --- Stagger delay ---
$delayLabel = New-Object System.Windows.Forms.Label
$delayLabel.Text = 'STAGGER DELAY (ms between windows)'
$delayLabel.Font = New-Object System.Drawing.Font('Segoe UI', 8, [System.Drawing.FontStyle]::Bold)
$delayLabel.ForeColor = $MutedColor
$delayLabel.Location = New-Object System.Drawing.Point(40, 520)
$delayLabel.Size = New-Object System.Drawing.Size(300, 16)
$form.Controls.Add($delayLabel)

$delayNumeric = New-Object System.Windows.Forms.NumericUpDown
$delayNumeric.Minimum = 0
$delayNumeric.Maximum = 5000
$delayNumeric.Increment = 100
$delayNumeric.Value = 400
$delayNumeric.BackColor = $PanelColor
$delayNumeric.ForeColor = $TextColor
$delayNumeric.Font = New-Object System.Drawing.Font('Segoe UI', 10)
$delayNumeric.Location = New-Object System.Drawing.Point(40, 540)
$delayNumeric.Size = New-Object System.Drawing.Size(150, 30)
$form.Controls.Add($delayNumeric)

# --- Terminal info ---
$terminalInfo = Find-PreferredTerminal
$terminalLabel = New-Object System.Windows.Forms.Label
$terminalText = switch ($terminalInfo.Kind) {
    'warp' { 'Detected: Warp. Opens windows in the cwd; you launch the CLI manually.' }
    'wt'   { 'Detected: Windows Terminal. Opens N tabs with the CLI auto-running.' }
    'cmd'  { 'Detected: cmd.exe. Opens N consoles with the CLI auto-running.' }
    default { 'Detected: unknown terminal.' }
}
$terminalLabel.Text = $terminalText
$terminalLabel.Font = New-Object System.Drawing.Font('Segoe UI', 8, [System.Drawing.FontStyle]::Italic)
$terminalLabel.ForeColor = $MutedColor
$terminalLabel.Location = New-Object System.Drawing.Point(40, 585)
$terminalLabel.Size = New-Object System.Drawing.Size(640, 20)
$form.Controls.Add($terminalLabel)

# --- Launch button ---
$launchBtn = New-StyledButton -Text 'LAUNCH AGENTS' -Primary $true
$launchBtn.Location = New-Object System.Drawing.Point(440, 620)
$launchBtn.Size = New-Object System.Drawing.Size(240, 50)
$launchBtn.Add_Click({
    $cwd = $dirBox.Text.Trim()
    if (-not (Test-Path $cwd -PathType Container)) {
        [System.Windows.Forms.MessageBox]::Show("Working directory does not exist:`n$cwd", 'Error', 'OK', 'Error') | Out-Null
        return
    }
    $provider = $providerCombo.SelectedItem
    $count = [int]$script:selectedLayout
    $flags = $flagsBox.Text.Trim()
    $cmd = Build-AgentCommand -Provider $provider -ExtraFlags $flags

    $launchBtn.Enabled = $false
    $launchBtn.Text = 'LAUNCHING...'

    for ($i = 1; $i -le $count; $i++) {
        $title = "$provider $i/$count"
        try {
            Start-AgentWindow -Cwd $cwd -CliCommand $cmd -Title $title -Terminal $terminalInfo
        } catch {
            [System.Windows.Forms.MessageBox]::Show("Failed to launch session ${i}: $_", 'Error', 'OK', 'Error') | Out-Null
        }
        if ($i -lt $count -and $delayNumeric.Value -gt 0) {
            Start-Sleep -Milliseconds ([int]$delayNumeric.Value)
        }
    }

    $launchBtn.Text = "LAUNCHED ${count} SESSIONS"
    $launchBtn.Enabled = $true
})
$form.Controls.Add($launchBtn)

# --- Cancel button ---
$cancelBtn = New-StyledButton -Text 'CLOSE'
$cancelBtn.Location = New-Object System.Drawing.Point(40, 620)
$cancelBtn.Size = New-Object System.Drawing.Size(120, 50)
$cancelBtn.Add_Click({ $form.Close() })
$form.Controls.Add($cancelBtn)

# Show
[void]$form.ShowDialog()
