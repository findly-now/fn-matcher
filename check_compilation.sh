#!/bin/bash

# Check if cargo is installed
if ! command -v cargo &> /dev/null; then
    echo "Cargo is not installed. Installing Rust..."
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
    source $HOME/.cargo/env
fi

cd /Users/jsarabia/IdeaProjects/Jsarabia/findly-now/fn-matcher

echo "Running cargo check..."
cargo check 2>&1 | tee compilation_output.txt

# Count errors
ERROR_COUNT=$(grep -c "error\[" compilation_output.txt || echo 0)
WARNING_COUNT=$(grep -c "warning:" compilation_output.txt || echo 0)

echo ""
echo "========================================="
echo "Compilation Summary:"
echo "Errors: $ERROR_COUNT"
echo "Warnings: $WARNING_COUNT"
echo "========================================="

if [ $ERROR_COUNT -eq 0 ]; then
    echo "✅ No compilation errors!"
else
    echo "❌ There are still $ERROR_COUNT compilation errors to fix."
    echo ""
    echo "First few errors:"
    grep -A 2 "error\[" compilation_output.txt | head -20
fi