# Copy rustover-init to rustover-setup for backwards compatibility
cp target\${env:TARGET}\release\rustover-init.exe target\${env:TARGET}\release\rustover-setup.exe

# Generate hashes
Get-ChildItem -LiteralPath ".\target\${env:TARGET}\release" -File | ForEach-Object {
  Get-FileHash -LiteralPath $_.FullName | ForEach-Object {
    [io.file]::WriteAllText($_.Path + ".sha256", $_.Hash.ToLower() + "`n")
  }
}

# Prepare bins for upload
$dest = "dist\$env:TARGET"
md -Force "$dest"
cp target\${env:TARGET}\release\rustover-init.exe "$dest/"
cp target\${env:TARGET}\release\rustover-init.exe.sha256 "$dest/"
cp target\${env:TARGET}\release\rustover-setup.exe "$dest/"
cp target\${env:TARGET}\release\rustover-setup.exe.sha256 "$dest/"

ls "$dest"
