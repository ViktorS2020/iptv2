#!/bin/bash
# Моніторинг пам'яті для aider + Ollama (локаль-незалежний)

MIN_FREE_MB=2000
CHECK_INTERVAL=10

echo "🔍 Запуск монітора пам'яті (мінімум ${MIN_FREE_MB} МБ вільно)..."

while true; do
    # Надійний спосіб: читаємо MemAvailable з /proc/meminfo (в KB), переводимо в MB
    FREE_MB=$(awk '/^MemAvailable:/ {printf "%d", $2/1024}' /proc/meminfo)
    
    # Якщо не вдалося прочитати — пропускаємо цикл
    if [ -z "$FREE_MB" ] || [ "$FREE_MB" -eq 0 ] 2>/dev/null; then
        sleep $CHECK_INTERVAL
        continue
    fi
    
    if [ "$FREE_MB" -lt "$MIN_FREE_MB" ]; then
        echo "⚠️  Мало пам'яті: ${FREE_MB} МБ (мінімум ${MIN_FREE_MB} МБ) — $(date '+%H:%M:%S')"
        
        # Ставимо aider на паузу
        AIDER_PID=$(pgrep -f "aider --model" | head -n1)
        if [ -n "$AIDER_PID" ]; then
            kill -STOP "$AIDER_PID" 2>/dev/null
            echo "   ⏸️  aider (PID $AIDER_PID) зупинено"
        fi
        
        # Вивантажуємо модель з Ollama, щоб звільнити RAM
        ollama stop qwen2.5-coder:14b 2>/dev/null
        echo "   🧹 Модель Ollama вивантажено"
        
        # Чекаємо поки пам'ять звільниться
        while [ "$FREE_MB" -lt "$MIN_FREE_MB" ]; do
            sleep 5
            FREE_MB=$(awk '/^MemAvailable:/ {printf "%d", $2/1024}' /proc/meminfo)
            [ -z "$FREE_MB" ] && FREE_MB=0
            echo "   ...чекаємо, вільно: ${FREE_MB} МБ"
        done
        
        echo "✅ Пам'ять звільнилася: ${FREE_MB} МБ"
        
        # Відновлюємо aider
        if [ -n "$AIDER_PID" ]; then
            kill -CONT "$AIDER_PID" 2>/dev/null
            echo "   ▶️  aider (PID $AIDER_PID) відновлено"
        fi
    fi
    
    sleep $CHECK_INTERVAL
done
