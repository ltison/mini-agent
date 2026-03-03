#!/usr/bin/env python3
"""
Rímske čísla na arabské - konverzačná funkcia
Converts Roman numerals to Arabic/integer numbers.
"""

def rimal_number_to_arabic(number: str) -> int:
    """
    Konvertuje rímsky znak do arabského čísla
    
    Args:
        number (str): Rímske číslo (napr. "XII", "XLIV")
    
    Returns:
        int: Arabské číslo
        
    Raises:
        ValueError: Ak je vstup neplatné rímske číslo
    """
    # Definícia hodnot rímských znakov v poriadku klesajúcej
    roman_values = {
        'M': 1000,
        'CM': 900,
        'D': 500,
        'CD': 400,
        'C': 100,
        'XC': 90,
        'L': 50,
        'XL': 40,
        'X': 10,
        'IX': 9,
        'V': 5,
        'IV': 4,
        'I': 1
    }
    
    # Odklikanie platnosti vstupu
    number = number.strip().upper()
    if not number:
        raise ValueError("Neplatné vstupné číslo - prázdy vstup")
    
    # Overenie platných symbolov
    for symbol in number:
        if symbol not in 'IMDCXL':
            raise ValueError(f"Neplatný rímsky znak: '{symbol}'")
    
    # Konverzia pomocou hodnot zobrazenia
    arabic = 0
    prev_value = 0
    
    # Iterácia v opačnom poradí pre lepší algoritmus
    for symbol in reversed(number):
        if symbol in roman_values and isinstance(roman_values[symbol], int):
            value = roman_values[symbol]
        else:
            raise ValueError("Neplatný znak")
        
        if value >= prev_value:
            arabic += value
        else:
            arabic -= value
        
        prev_value = value
    
    return arabic


def main():
    """Hlavná funkcia pre konverzu"""
    
    while True:
        print("\n" + "="*40)
        print("   KONVERTÉOR RÍMSKÝCH ČÍSEL NA ARABSKÉ")
        print("="*40)
        
        try:
            input_num = input("Ved' rímske číslo (alebo 'exit' na ukončenie): ")
        except EOFError:
            print("\nZáver programovania.")
            break
        
        if input_num.lower() in ['exit', 'quitted']:
            break
            
        if not input_num.strip():
            continue
        
        try:
            result = rimal_number_to_arabic(input_num)
            print(f"\nVstup:  {input_num}")
            print(f"Výstup: {result}")
            
            # Vytvoriť náhodné príklady pre skúšku
            test_numbers = ['IV', 'VI', 'XII', 'XXIII', 'XLIX', 'MCMXCIV']
            print("\nPríkladov pre kontrolu:")
            for test in test_numbers:
                res = rimal_number_to_arabic(test)
                print(f"  {test} -> {res}")
                
        except ValueError as e:
            print(f"\nChyba: {e}")
            continue
        except KeyError as e:
            print(f"\nNeznámy rímsky znak: {e}")


if __name__ == "__main__":
    main()

print("""

PRÍKLADY RÍMSKÝCH ČÍSEL:
I  = 1
II  = 2
III = 3
IV  = 4 (5-1)
V  = 5
VI  = 6
IX  = 9 (10-1)
X  = 10
XI  = 11
XII = 12
XXIII = 23
XLIX = 49
D  = 500
MCMXCIV = 1994

""")